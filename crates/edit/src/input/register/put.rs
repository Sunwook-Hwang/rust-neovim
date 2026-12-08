//! Character, line and block puts own their mutation sequence in Rust.
use super::YankRegister;
pub(crate) use crate::fold::reovim_fold_has as fold;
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
#[inline]
pub(crate) fn terminal_paste(count: i32, lines: &[ApiString]) {
    // SAFETY: `lines` slice is valid for `lines.len()` entries; terminal paste API is live.
    unsafe {
        crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_paste(count, lines.as_ptr(), lines.len())
    }
}
pub(crate) use crate::options::lifecycle::reovim_get_ve_flags as virtual_flags;
pub(crate) use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice as splice;
pub(crate) use crate::value::indent::retired::entry_preprocs_left as preprocessor_left;
pub(crate) use crate::value::operators::reovim_adjust_cursor_eol as adjust_eol;
#[inline]
pub(crate) fn get_indent() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and current line are live.
    unsafe {
        let b = buffer().cast::<u8>();
        crate::value::indent::reovim_indent_size_ts(
            current_text(),
            *b.add(crate::value::indent::retired::B_P_TS).cast::<i64>(),
            *b.add(crate::value::indent::retired::B_P_VTS_ARRAY)
                .cast::<*mut i32>(),
        )
    }
}
#[inline]
pub(crate) fn empty_register(name: i32) {
    // SAFETY: Single-threaded editor runtime; error reporting globals are live.
    unsafe {
        let text = if name == 0 {
            c"\"".as_ptr().cast()
        } else {
            crate::message::translated(name, false)
        };
        crate::message::typed_error(c"E353: Nothing in register %s".as_ptr().cast(), text, false)
    }
}
#[inline]
pub(crate) fn too_long() {
    // SAFETY: Single-threaded editor runtime; static error message global is live.
    unsafe {
        crate::message::reovim_emsg((crate::input::prompt::prompt_hf::translate)(
            (&raw const crate::startup::globals_retired::e_resulting_text_too_long).cast::<u8>(),
        ));
    }
}
pub(crate) use crate::message::reovim_msgmore as more_lines;
fn buffer() -> *mut c_void {
    // SAFETY: Single-threaded editor runtime; `curbuf` is a live global pointer.
    unsafe { *super::reg_hf::current_buffer() }
}
fn window() -> *mut c_void {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live global pointer.
    unsafe { *super::reg_hf::current_window() }
}
fn cursor() -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curwin` is live and `WINDOW_CURSOR` is `w_cursor`.
    unsafe {
        window()
            .cast::<u8>()
            .add(crate::input::buffer::WINDOW_CURSOR)
            .cast()
    }
}
fn start() -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `BUF_OP_START` is `b_op_start`.
    unsafe {
        buffer()
            .cast::<u8>()
            .add(super::retired::BUF_OP_START)
            .cast()
    }
}
fn end() -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `BUF_OP_END` is `b_op_end`.
    unsafe { buffer().cast::<u8>().add(super::retired::BUF_OP_END).cast() }
}
use memline::{reovim_ml_get as line, reovim_ml_length as length};
fn current_text() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor.lnum` is a valid line.
    unsafe { line((*cursor()).line) }
}
fn cursor_text() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor.col` is within the current line.
    unsafe { current_text().add((*cursor()).col as usize) }
}
fn lines() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `B_ML_LINE_COUNT` is `b_ml.ml_line_count`.
    unsafe {
        *buffer()
            .cast::<u8>()
            .add(crate::value::indent::retired::B_ML_LINE_COUNT)
            .cast::<i32>()
    }
}
fn is_terminal() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `BUF_TERMINAL` is `terminal`.
    unsafe {
        !(*buffer()
            .cast::<u8>()
            .add(crate::input::register::retired::BUF_TERMINAL)
            .cast::<*mut c_void>())
        .is_null()
    }
}
use crate::value::operators::XmallocLineBuf;
fn cluster(text: &CStr) -> i32 {
    // SAFETY: `text` is a valid NUL-terminated UTF-8 string.
    unsafe {
        crate::grapheme::reovim_utfc_ptr2len(
            text.as_ptr().cast(),
            crate::value::mbyte::retired::utf_composinglike,
        )
    }
}
use crate::input::edit::lifecycle::cursor_character as character;
use crate::value::mbyte::reovim_utf_head_off as head;
fn append(n: i32, text: &[u8], len: i32) -> i32 {
    // SAFETY: `text` is a valid NUL-terminated buffer (or bounded by `len`); `curbuf` is live.
    unsafe { memline::reovim_ml_append_current(n, text.as_ptr().cast_mut(), len, 0) }
}
fn replace(n: i32, line: XmallocLineBuf) -> *mut u8 {
    let raw = line.into_xmalloc_cstr();
    // SAFETY: `raw` is a fresh xmalloc-owned NUL-terminated line transferred to `ml_replace`.
    unsafe {
        memline::reovim_ml_replace_current(n, raw, false);
    }
    raw
}
fn save(a: i32, b: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` undo state is live.
    unsafe { undo::reovim_undo_save_current(a, b) != 0 }
}
fn save_cursor() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` undo state is live.
    unsafe { undo::reovim_undo_save_cursor() != 0 }
}
fn visual_position(first: Option<&mut i32>, middle: Option<&mut i32>, last: Option<&mut i32>) {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curwin->w_cursor` are live.
    unsafe {
        crate::cursor::plines::vcol(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window()),
            &mut *cursor(),
            first,
            middle,
            last,
        )
    }
}
use crate::cursor::plines::next;
fn splice_columns(line: i32, col: i32, old: i32, new: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` extmark state is live.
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
fn changed_lines(first: i32, col: i32, last: i32, extra: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` change tracking is live.
    unsafe { change::views::reovim_change_lines(buffer(), first, col, last, extra, true) }
}
fn visual_boundary(offset: usize) -> Position {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `offset` is a `b_visual` field.
    unsafe { *buffer().cast::<u8>().add(offset).cast() }
}

/// Choose the insert/change/append command byte (`'c'`, `'i'`, `'a'`) for `.` register put.
fn dot_put_command(visual_active: bool, visual_mode: i32, flags: i32, direction: i32) -> i32 {
    if visual_active && visual_mode != 86 {
        99
    } else if flags & 8 != 0 {
        105
    } else if direction == 1 {
        97
    } else {
        105
    }
}

/// Scan `=` expression register bytes (excluding trailing NUL) to determine line count and
/// motion (`1` if ending in `\n`, `0` otherwise).
fn expr_register_line_layout(bytes: &[u8]) -> (usize, i32) {
    let mut lines = 1usize;
    let mut motion = 0i32;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            if i + 1 == bytes.len() {
                motion = 1;
                break;
            }
            lines += 1;
        }
    }
    (lines, motion)
}

/// Split `=` register bytes in-place by replacing `\n` delimiters with NUL, returning `(offset, len)`
/// for each line segment.
fn split_expr_register_lines(buf: &mut [u8]) -> Vec<(usize, usize)> {
    let mut segments = Vec::new();
    let mut start = 0usize;
    loop {
        let mut end = start;
        while end < buf.len() && buf[end] != 0 && buf[end] != b'\n' {
            end += 1;
        }
        segments.push((start, end - start));
        if end >= buf.len() || buf[end] == 0 {
            break;
        }
        buf[end] = 0;
        start = end + 1;
        if start >= buf.len() || buf[start] == 0 {
            break;
        }
    }
    segments
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BlockLineSplice {
    text_col: i32,
    before: i32,
    after: i32,
    deleted: i32,
}

/// Compute padding and tab-splitting adjustments for inserting a blockwise line at `col`
/// after scanning to `(text_col, virtual_col)` with last character width `increment`.
fn compute_block_line_splice(
    old: &[u8],
    mut text_col: i32,
    virtual_col: i32,
    col: i32,
    increment: i32,
) -> BlockLineSplice {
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
        while text_col > 0 && (old[text_col as usize] & 0xC0) == 0x80 {
            text_col -= 1;
        }
        if old.get(text_col as usize).copied() != Some(b'\t') {
            deleted = 0;
            after = 0;
        }
    }
    BlockLineSplice {
        text_col,
        before,
        after,
        deleted,
    }
}

/// Checked total inserted byte length for one blockwise put line, returning `None` on overflow.
fn check_block_put_length(
    count: i32,
    yank_length: i32,
    padding: i32,
    before: i32,
    after: i32,
) -> Option<usize> {
    let unit = yank_length + padding;
    if unit != 0 && count > (i32::MAX - (before + after)) / unit {
        return None;
    }
    Some(count as usize * unit as usize + before as usize + after as usize)
}

/// Compute the target indent for a line inserted by `]p` / `[p` (`PUT_FIXINDENT`).
fn compute_adjusted_put_indent(
    first_byte: u8,
    preprocs_left: bool,
    first_indent: &mut bool,
    original_indent: i32,
    current_indent: i32,
    indent_diff: &mut i32,
) -> i32 {
    if (first_byte == b'#' && preprocs_left) || first_byte == 0 {
        0
    } else if *first_indent {
        *indent_diff = original_indent - current_indent;
        *first_indent = false;
        original_indent
    } else {
        (current_indent + *indent_diff).max(0)
    }
}

/// Parameters describing a single line splice for blockwise put (`motion == 2`).
struct BlockPutSpec<'a> {
    text_col: usize,
    deleted: usize,
    before: usize,
    after: usize,
    yank: &'a [u8],
    count: i32,
    padding: usize,
    short: bool,
}

/// Pure Safe Rust builder for a blockwise-put line (`motion == 2`), returning
/// `(built_line, inserted_byte_count)` for `ml_replace` and `extmark_splice`.
fn build_block_put_line(old: &[u8], spec: BlockPutSpec<'_>) -> (XmallocLineBuf, usize) {
    let tail_start = (spec.text_col + spec.deleted).min(old.len());
    let tail = &old[tail_start..];
    let repeat_count = spec.count.max(0) as usize;
    let mut out = XmallocLineBuf::with_capacity(
        spec.text_col
            + spec.before
            + repeat_count * (spec.yank.len() + spec.padding)
            + spec.after
            + tail.len(),
    );
    out.push_slice(&old[..spec.text_col]);
    out.push_repeat(b' ', spec.before);
    for repeat in 0..repeat_count {
        out.push_slice(spec.yank);
        if (repeat + 1 < repeat_count || !spec.short) && spec.padding > 0 {
            out.push_repeat(b' ', spec.padding);
        }
    }
    out.push_repeat(b' ', spec.after);
    out.push_slice(tail);
    let inserted = out.len() - spec.text_col - tail.len();
    (out, inserted)
}

/// Pure Safe Rust builder for a single-line charwise put (`motion == 0, size == 1`).
fn build_charwise_single_put_line(
    old: &[u8],
    col: usize,
    yank: &[u8],
    count: i32,
) -> XmallocLineBuf {
    let split = col.min(old.len());
    let repeat_count = count.max(0) as usize;
    let mut out = XmallocLineBuf::with_capacity(old.len() + repeat_count * yank.len());
    out.push_slice(&old[..split]);
    for _ in 0..repeat_count {
        out.push_slice(yank);
    }
    out.push_slice(&old[split..]);
    out
}

/// Pure Safe Rust builder for the appended tail line of a multi-line charwise put (NUL-terminated).
fn build_charwise_tail_line(last_yank: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(last_yank.len() + suffix.len() + 1);
    out.extend_from_slice(last_yank);
    out.extend_from_slice(suffix);
    out.push(0);
    out
}

/// Pure Safe Rust builder for the replaced head line of a multi-line charwise put.
fn build_charwise_head_line(old_prefix: &[u8], first_yank: &[u8]) -> XmallocLineBuf {
    let mut out = XmallocLineBuf::with_capacity(old_prefix.len() + first_yank.len());
    out.push_slice(old_prefix);
    out.push_slice(first_yank);
    out
}

/// Computes `(last_line_size, total_splice_bytes)` across a multi-line put register slice.
fn compute_put_splice_bytes(entries: &[ApiString]) -> (i32, isize) {
    let Some((last, head)) = entries.split_last() else {
        return (0, 0);
    };
    let head_bytes: isize = head.iter().map(|e| e.size as isize + 1).sum();
    let last_size = last.size as i32;
    (last_size, head_bytes + last_size as isize)
}

/// Clamp a post-put cursor column to `line_len`, returning `(col, extra_virtual_col)`.
fn clamp_put_cursor_col(col: i32, line_len: i32, ve: u32) -> (i32, i32) {
    if col > line_len {
        let extra = if ve == 4 { col - line_len } else { 0 };
        (line_len, extra)
    } else {
        (col, 0)
    }
}

/// # Safety
/// Native put arguments, register ownership and current state follow the original
/// register contract. Undo may reenter before source register storage is borrowed.
pub unsafe fn reovim_do_put(
    name: i32,
    mut reg: *mut YankRegister,
    mut direction: i32,
    mut count: i32,
    flags: i32,
) {
    unsafe {
        let original_start = *start();
        let original_end = *end();
        let ve = virtual_flags(window());
        if crate::input::complete::tail::reovim_ins_compl_preinsert_effect() {
            crate::input::complete::reovim_ins_compl_delete(false);
        }
        *start() = *cursor();
        *end() = *cursor();
        if name == 46 && reg.is_null() {
            let command = dot_put_command(
                *crate::input::buffer::buffer_hf::visual_active(),
                reovim_base::editor_globals::visual_mode(),
                flags,
                direction,
            );
            if flags & 8 != 0 {
                reovim_do_put(95, ptr::null_mut(), direction, 1, 8);
                buffer::reovim_stuffcharReadbuff(command);
                while count > 0 {
                    edit::text::reovim_stuff_inserted(0, 1, i32::from(count != 1));
                    if count != 1 {
                        buffer::reovim_stuffReadbuff(c"\n ".as_ptr().cast());
                        buffer::reovim_stuffcharReadbuff(21);
                    }
                    count -= 1;
                }
            } else {
                edit::text::reovim_stuff_inserted(command, count, 0);
            }
            if flags & 2 != 0 {
                if flags & 8 != 0 {
                    buffer::reovim_stuffReadbuff(c"j0".as_ptr().cast());
                } else {
                    let p = cursor_text();
                    let past = *p == 0;
                    let at_end = !past && *p.add(cluster(CStr::from_ptr(p.cast())) as usize) == 0;
                    let eof = lines() == (*cursor()).line && past;
                    if ve == 4 || ve == 8 || !(at_end || eof) {
                        buffer::reovim_stuffcharReadbuff(108);
                    }
                }
            } else if flags & 8 != 0 {
                buffer::reovim_stuffReadbuff(c"g'[".as_ptr().cast());
            }
            if command == 97 {
                save((*cursor()).line, (*cursor()).line + 1);
            }
            return;
        }
        let mut special = ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
        let mut allocated = false;
        if reg.is_null()
            && super::reovim_get_spec_reg(name, &mut special.data, &mut allocated, true)
            && special.data.is_null()
        {
            return;
        }
        if !is_terminal() && !save((*cursor()).line, (*cursor()).line + 1) {
            return;
        }
        let mut expr_lines: Vec<ApiString> = Vec::new();
        let mut motion;
        let size;
        let width;
        let array: *mut ApiString;
        if !special.data.is_null() {
            special.size = CStr::from_ptr(special.data.cast()).to_bytes().len();
            motion = 0;
            width = 0;
            if name == 61 {
                let expr_bytes = core::slice::from_raw_parts_mut(special.data, special.size);
                let (n, expr_motion) = expr_register_line_layout(expr_bytes);
                motion = expr_motion;
                size = n;
                let segments = split_expr_register_lines(expr_bytes);
                expr_lines = segments
                    .into_iter()
                    .map(|(offset, seg_len)| ApiString {
                        data: special.data.add(offset),
                        size: seg_len,
                    })
                    .collect();
                array = expr_lines.as_mut_ptr();
            } else {
                size = 1;
                array = ptr::addr_of_mut!(special);
            }
        } else {
            if reg.is_null() {
                reg = super::reovim_get_yank_register(name, 0);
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
                let slice = if size == 0 || array.is_null() {
                    &[]
                } else {
                    core::slice::from_raw_parts(array, size)
                };
                terminal_paste(count, slice);
                break 'body;
            }
            if motion == 1 {
                if flags & 16 != 0 {
                    if !save_cursor() {
                        break 'body;
                    }
                    let current = current_text();
                    let cur_len = length((*cursor()).line).max(0) as usize;
                    let cur_slice = core::slice::from_raw_parts(current, cur_len);
                    let orig_col = ((*cursor()).col.max(0) as usize).min(cur_len);
                    let mut split_idx = orig_col;
                    if direction == 1 && split_idx < cur_len {
                        split_idx = (split_idx
                            + cluster(CStr::from_ptr(current.add(split_idx).cast())) as usize)
                            .min(cur_len);
                    }
                    split = split_idx as i32;
                    let tail_buf = build_charwise_tail_line(&[], &cur_slice[split_idx..]);
                    append((*cursor()).line, &tail_buf, 0);
                    replace(
                        (*cursor()).line,
                        XmallocLineBuf::from_slice(&cur_slice[..split_idx]),
                    );
                    added += 1;
                    direction = 1;
                    crate::storage::updates::reovim_update_changes(
                        buffer(),
                        (*cursor()).line,
                        1,
                        1,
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
                if !save((*cursor()).line - 1, bottom) {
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
                if !if crate::storage::buffer::reovim_buffer_empty(buffer()) {
                    save(0, 2)
                } else {
                    save(number - 1, number)
                } {
                    break 'body;
                }
                (*cursor()).line = if direction == 1 { number - 1 } else { number };
                *start() = *cursor();
            } else if !save_cursor() {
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
                        visual_position(Some(&mut col), None, Some(&mut end_col));
                    } else {
                        visual_position(None, None, Some(&mut col));
                    }
                    (*cursor()).col += cluster(CStr::from_ptr(cursor_text().cast()));
                    col += 1;
                } else {
                    visual_position(Some(&mut col), None, Some(&mut end_col));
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
                        if append(lines(), b"\0", 1) == 0 {
                            break;
                        }
                        added += 1;
                        appended = 1;
                    }
                    let old = current_text();
                    let old_length = length((*cursor()).line);
                    // Native init_size initializes every field read by char_size, including
                    // the iterator when inline text is present. Never form a Rust value.
                    let mut context = crate::input::empty_character_size_context();
                    let raw = (&raw mut context).cast();
                    let mut info = crate::render::char_info(old);
                    let mut virtual_col = 0;
                    if col > 0 && *info.ptr != 0 {
                        let typ = crate::cursor::init_size(raw, window(), (*cursor()).line, old);
                        while virtual_col < col && *info.ptr != 0 {
                            // Fast non-tab ASCII width is the live chartab value; regular
                            // decoration/wrap, tabs and Unicode stay with the Native service.
                            increment = if typ && *info.ptr < 128 && *info.ptr != 9 {
                                i32::from(
                                    *crate::value::expression::text::chartab()
                                        .add(*info.ptr as usize)
                                        & 7,
                                )
                            } else {
                                crate::cursor::char_size(
                                    typ,
                                    virtual_col,
                                    info.ptr,
                                    info.chr.value,
                                    raw,
                                )
                                .width
                            };
                            virtual_col += increment;
                            info = next(info);
                        }
                    }
                    let p = info.ptr;
                    text_col = p.offset_from(old) as i32;
                    let short = virtual_col < col || (virtual_col == col && *p == 0);
                    let old_slice = core::slice::from_raw_parts(old, old_length as usize);
                    let splice_plan =
                        compute_block_line_splice(old_slice, text_col, virtual_col, col, increment);
                    text_col = splice_plan.text_col;
                    let before = splice_plan.before;
                    let after = splice_plan.after;
                    let deleted = splice_plan.deleted;
                    let bytes = *array.add(index);
                    let yank_length = bytes.size as i32;
                    let mut padding = 0;
                    if flags & 64 == 0 {
                        padding = width + 1;
                        let mut info = crate::render::char_info(bytes.data);
                        if *info.ptr != 0 {
                            let typ = crate::cursor::init_size(raw, window(), 0, bytes.data);
                            while *info.ptr != 0 {
                                padding -= if typ && *info.ptr < 128 && *info.ptr != 9 {
                                    i32::from(
                                        *crate::value::expression::text::chartab()
                                            .add(*info.ptr as usize)
                                            & 7,
                                    )
                                } else {
                                    crate::cursor::char_size(typ, 0, info.ptr, info.chr.value, raw)
                                        .width
                                };
                                info = next(info);
                            }
                        }
                        padding = padding.max(0);
                    }
                    let Some(_) =
                        check_block_put_length(count, yank_length, padding, before, after)
                    else {
                        too_long();
                        break;
                    };
                    let yank_slice = if yank_length <= 0 || bytes.data.is_null() {
                        &[][..]
                    } else {
                        core::slice::from_raw_parts(bytes.data, yank_length as usize)
                    };
                    let (built, inserted) = build_block_put_line(
                        old_slice,
                        BlockPutSpec {
                            text_col: text_col as usize,
                            deleted: deleted as usize,
                            before: before as usize,
                            after: after as usize,
                            yank: yank_slice,
                            count,
                            padding: padding as usize,
                            short,
                        },
                    );
                    total = inserted;
                    replace((*cursor()).line, built);
                    splice_columns(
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
                changed_lines(first_line, 0, (*start()).line + size as i32 - added, added);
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
                        let bytes = cluster(CStr::from_ptr(cursor_text().cast()));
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
                                col = if crate::cursor::reovim_getvpos(
                                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                        window(),
                                    ),
                                    &mut pos,
                                    vcol,
                                ) != 0
                                {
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
                            let old_slice =
                                core::slice::from_raw_parts(old, old_length.max(0) as usize);
                            let yank_slice = core::slice::from_raw_parts(
                                (*array).data,
                                yank_length.max(0) as usize,
                            );
                            let new = replace(
                                number,
                                build_charwise_single_put_line(
                                    old_slice,
                                    col.max(0) as usize,
                                    yank_slice,
                                    count,
                                ),
                            );
                            head_offset = head(new, new.add(col as usize + total - 1));
                            if number == (*cursor()).line {
                                before_cursor(window());
                                invalidate_bottom(window());
                                (*cursor()).col += total as i32 - 1;
                            }
                            change::views::reovim_change_bytes(number, col);
                            splice_columns(number - 1, col, 0, total as i32);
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
                    if total != 0
                        && (reovim_base::editor_globals::restart_edit() != 0 || flags & 2 != 0)
                    {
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
                            let old_ptr = line(number);
                            let old_len = length(number).max(0) as usize;
                            let split_col = (col.max(0) as usize).min(old_len);
                            let suffix = core::slice::from_raw_parts(
                                old_ptr.add(split_col),
                                old_len - split_col,
                            );
                            let last_entry = *array.add(size - 1);
                            let last_bytes = if last_entry.size == 0 || last_entry.data.is_null() {
                                &[][..]
                            } else {
                                core::slice::from_raw_parts(last_entry.data, last_entry.size)
                            };
                            let tail_line = build_charwise_tail_line(last_bytes, suffix);
                            append(number, &tail_line, 0);
                            new_line += 1;
                            let old_prefix = core::slice::from_raw_parts(line(number), split_col);
                            let first_yank = if yank_length <= 0 || (*array).data.is_null() {
                                &[][..]
                            } else {
                                core::slice::from_raw_parts((*array).data, yank_length as usize)
                            };
                            replace(number, build_charwise_head_line(old_prefix, first_yank));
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
                                let inserted =
                                    memline::reovim_ml_append_bulk_ptrs(buffer(), number, &bulk, 0);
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
                                let entry_slice = if entry.data.is_null() {
                                    b"\0"
                                } else {
                                    core::slice::from_raw_parts(entry.data, entry.size + 1)
                                };
                                if append(number, entry_slice, (entry.size + 1) as i32) == 0 {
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
                                let indent = compute_adjusted_put_indent(
                                    *text,
                                    preprocessor_left(),
                                    &mut first_indent,
                                    original_indent,
                                    get_indent(),
                                    &mut indent_diff,
                                );
                                indent::reovim_set_indent(indent, 8);
                                *cursor() = old_pos;
                                if repeat == count && index == size - 1 {
                                    length_diff -= length(number);
                                }
                            }
                            index += 1;
                        }
                        let (last_size, bytes) = if motion == 0 || (motion == 1 && flags & 16 != 0)
                        {
                            let entries = core::slice::from_raw_parts(array, size);
                            compute_put_splice_bytes(entries)
                        } else {
                            (0, 0)
                        };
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
                    );
                    if motion == 0 {
                        changed_lines((*cursor()).line, col, (*cursor()).line + 1, added);
                    } else {
                        changed_lines((*start()).line, 0, (*start()).line, added);
                    }
                    (*end()).line = new_line;
                    col = ((*array.add(size - 1)).size as i32 - length_diff).max(0);
                    (*end()).col = if col > 1 {
                        let mut value = col - 1;
                        if (*array.add(size - 1)).size > 0 {
                            value -= head(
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
                    if flags & 4 != 0 {
                        (*cursor()).line = number;
                        edit::motion::reovim_beginline(5);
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
                        edit::motion::reovim_beginline(5);
                    } else {
                        *cursor() = new_cursor;
                    }
                }
            }
            more_lines(added);
            *window()
                .cast::<u8>()
                .add(crate::cursor::WIN_SET_CURSWANT)
                .cast::<i32>() = 1;
            let len = length((*cursor()).line);
            if (*cursor()).col > len {
                let (clamped_col, extra) = clamp_put_cursor_col((*cursor()).col, len, ve);
                if ve == 4 {
                    (*cursor()).extra = extra;
                }
                (*cursor()).col = clamped_col;
            }
        }
        if *crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<i32>()
            & 0x800
            != 0
        {
            *start() = original_start;
            *end() = original_end;
        }
        if allocated {
            crate::input::free(special.data.cast());
        }
        drop(expr_lines);
        if !is_terminal() {
            *crate::input::buffer::buffer_hf::visual_active() = false;
        }
        adjust_eol();
    }
}
pub(crate) use crate::cursor::viewport::reovim_changed_cline_bef_curs as before_cursor;
pub(crate) use crate::cursor::viewport::reovim_invalidate_botline_win as invalidate_bottom;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_put_command_selection() {
        assert_eq!(
            dot_put_command(true, i32::from(b'v'), 0, 1),
            i32::from(b'c')
        );
        assert_eq!(
            dot_put_command(true, i32::from(b'V'), 0, 1),
            i32::from(b'a')
        );
        assert_eq!(dot_put_command(false, 0, 8, 1), i32::from(b'i'));
        assert_eq!(dot_put_command(false, 0, 0, 1), i32::from(b'a'));
        assert_eq!(dot_put_command(false, 0, 0, -1), i32::from(b'i'));
    }

    #[test]
    fn expr_register_layout_and_split() {
        assert_eq!(expr_register_line_layout(b""), (1, 0));
        assert_eq!(expr_register_line_layout(b"hello"), (1, 0));
        assert_eq!(expr_register_line_layout(b"a\nb"), (2, 0));
        assert_eq!(expr_register_line_layout(b"a\nb\n"), (2, 1));

        let mut buf = b"foo\nbar\n".to_vec();
        let segs = split_expr_register_lines(&mut buf);
        assert_eq!(segs, vec![(0, 3), (4, 3)]);
        assert_eq!(&buf[0..3], b"foo");
        assert_eq!(buf[3], 0);
        assert_eq!(&buf[4..7], b"bar");
        assert_eq!(buf[7], 0);
    }

    #[test]
    fn compute_block_line_splice_short_tab_and_wide_char() {
        // Short line: pad `before` spaces
        assert_eq!(
            compute_block_line_splice(b"ab", 2, 2, 5, 1),
            BlockLineSplice {
                text_col: 2,
                before: 3,
                after: 0,
                deleted: 0,
            }
        );
        // Overshot a tab at index 0 (width 8, target col 3) -> split into 3 before, 5 after, delete 1 tab
        assert_eq!(
            compute_block_line_splice(b"\tx", 1, 8, 3, 8),
            BlockLineSplice {
                text_col: 0,
                before: 3,
                after: 5,
                deleted: 1,
            }
        );
        // Overshot a wide 3-byte UTF-8 char '한' (width 2, target col 1) -> walk back to byte 0, not a tab
        let wide = "한a".as_bytes();
        assert_eq!(
            compute_block_line_splice(wide, 3, 2, 1, 2),
            BlockLineSplice {
                text_col: 0,
                before: 1,
                after: 0,
                deleted: 0,
            }
        );
    }

    #[test]
    fn block_put_length_indent_and_cursor_clamp() {
        assert_eq!(check_block_put_length(3, 4, 2, 1, 1), Some(20));
        assert_eq!(check_block_put_length(i32::MAX, 2, 0, 0, 0), None);

        let mut first = true;
        let mut diff = 0;
        assert_eq!(
            compute_adjusted_put_indent(b'#', true, &mut first, 8, 4, &mut diff),
            0
        );
        assert!(first);
        assert_eq!(
            compute_adjusted_put_indent(b'x', true, &mut first, 8, 4, &mut diff),
            8
        );
        assert!(!first);
        assert_eq!(diff, 4);
        assert_eq!(
            compute_adjusted_put_indent(b'y', true, &mut first, 8, 6, &mut diff),
            10
        );

        assert_eq!(clamp_put_cursor_col(10, 4, 4), (4, 6));
        assert_eq!(clamp_put_cursor_col(10, 4, 0), (4, 0));
        assert_eq!(clamp_put_cursor_col(2, 4, 4), (2, 0));
    }

    #[test]
    fn put_line_builders_and_splice_byte_counts() {
        let (blk, ins) = build_block_put_line(
            b"abcdef",
            BlockPutSpec {
                text_col: 2,
                deleted: 1,
                before: 1,
                after: 2,
                yank: b"XY",
                count: 2,
                padding: 1,
                short: false,
            },
        );
        assert_eq!(ins, 9);
        assert_eq!(blk.as_slice(), b"ab XY XY   def");

        // Short target line omits trailing padding on final repeat.
        let (blk_short, ins_short) = build_block_put_line(
            b"ab",
            BlockPutSpec {
                text_col: 2,
                deleted: 0,
                before: 1,
                after: 0,
                yank: b"XY",
                count: 2,
                padding: 2,
                short: true,
            },
        );
        assert_eq!(ins_short, 7);
        assert_eq!(blk_short.as_slice(), b"ab XY  XY");

        let single = build_charwise_single_put_line(b"abef", 2, b"cd", 2);
        assert_eq!(single.as_slice(), b"abcdcdef");

        assert_eq!(build_charwise_tail_line(b"tail", b"rest"), b"tailrest\0");
        assert_eq!(
            build_charwise_head_line(b"pre", b"first").as_slice(),
            b"prefirst"
        );

        let entries = [
            ApiString {
                data: core::ptr::null_mut(),
                size: 3,
            },
            ApiString {
                data: core::ptr::null_mut(),
                size: 5,
            },
            ApiString {
                data: core::ptr::null_mut(),
                size: 2,
            },
        ];
        assert_eq!(compute_put_splice_bytes(&entries), (2, 12));
        assert_eq!(compute_put_splice_bytes(&[]), (0, 0));
    }
}
