//! Character, line and block puts own their mutation sequence in Rust.
use crate::cursor::{plines::LineCells, with_buf_line_cstr, with_cursor_mut};
use crate::storage::memline::TerminatedLines as _;
use crate::{
    input::{buffer, edit, edit::lifecycle::cursor_character as character},
    storage::{change, memline, undo},
    value::{
        indent, indent_options,
        mbyte::{Position, utf_head_off_slice},
        operators::adjust_cursor_eol as adjust_eol,
    },
};
use core::{ops::Range, ptr};
use reovim_base::{
    live_state::CurrentView,
    registers,
    window_cursor::{cursor, set_cursor, set_cursor_line, update_cursor},
    yank_register::{RegisterLine, YankRegister},
};
use reovim_state::typed_refs::{
    BufferRef, BufferTag, Field, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, WindowRef,
    buf, win,
};
use std::{borrow::Cow, ffi::CString};

const VIEWPORT_CLEAR_MASK: i32 = 1 | 2 | 4 | 8 | 16 | 32 | 64 | 128;

#[inline]
fn curwin_live<'a>() -> LiveWindow<'a> {
    crate::value::window::host::curwin_live().expect("live curwin")
}

#[inline]
fn curwin_live_mut<'a>() -> LiveWindowMut<'a> {
    crate::value::window::host::curwin_live_mut().expect("live curwin")
}

#[inline]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("live curbuf")
}

#[inline]
fn curbuf_live_mut<'a>() -> LiveBufferMut<'a> {
    crate::value::window::host::curbuf_live_mut().expect("live curbuf")
}

#[inline]
fn curwin_ref<'a>() -> LiveWindow<'a> {
    curwin_live()
}

#[inline]
fn curbuf_ref<'a>() -> LiveBuffer<'a> {
    curbuf_live()
}

#[inline]
fn op_start() -> Position {
    curbuf_live().read(buf::OP_START)
}

#[inline]
fn set_op_start(pos: Position) {
    curbuf_live_mut().write(buf::OP_START, pos);
}

#[inline]
fn op_end() -> Position {
    curbuf_live().read(buf::OP_END)
}

#[inline]
fn set_op_end(pos: Position) {
    curbuf_live_mut().write(buf::OP_END, pos);
}

/// Lets the marks '[ and '] of the current buffer begin at `pos`.
#[inline]
fn set_op_area(view: CurrentView<'_>, pos: Position) {
    let mut buffer = view.buffer.to_mut();
    buffer.write(buf::OP_START, pos);
    buffer.write(buf::OP_END, pos);
}

#[inline]
fn line_count() -> i32 {
    curbuf_live().line_count()
}

#[inline]
fn line_len(n: i32) -> i32 {
    crate::cursor::buf_line_len(curbuf_ref(), n)
}

#[inline]
fn is_terminal() -> bool {
    curbuf_live().read(buf::TERMINAL).is_some()
}

#[inline]
fn is_buffer_empty() -> bool {
    curbuf_live().line_count() == 1 && line_len(1) == 0
}

#[inline]
fn stuff_ascii_readbuff(bytes: &[u8]) {
    for &b in bytes {
        buffer::reovim_stuff_char(i32::from(b));
    }
}

#[inline]
fn terminal_paste(count: i32, lines: &[RegisterLine]) {
    let lines: Vec<&[u8]> = lines.iter().map(RegisterLine::as_bytes).collect();
    crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_paste(count, &lines);
}

#[inline]
fn virtual_flags() -> u32 {
    curwin_live().virtual_edit_flags()
}

#[inline]
fn empty_register(name: i32) {
    let shown;
    let text = if name == 0 {
        &b"\""[..]
    } else {
        let format = reovim_base::typed_refs::buffer_file_format(Some(curbuf_live()));
        shown = crate::message::translated(name, false, format);
        &shown
    };
    crate::message::semsg_fmt(
        c"E353: Nothing in register %s",
        &[crate::message::FormatArg::Bytes(text)],
    );
}

#[inline]
fn too_long() {
    crate::message::emsg_cstr(reovim_base::errors::E_RESULTING_TEXT_TOO_LONG);
}

#[inline]
fn cluster_len(bytes: &[u8]) -> usize {
    match bytes {
        [] | [0, ..] => 0,
        [..0x80] | [..0x80, ..0x80, ..] => 1,
        _ => crate::grapheme::cluster_len_slice::<true>(
            bytes,
            crate::value::mbyte::arabic_shaping(),
            |c1, c2, state| crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state)),
        ),
    }
}

/// Puts `with` in the place of the bytes `range` of line `n` of the current buffer. The line cache
/// takes the change: only `with` is copied into a line that was edited before. A line ends at its
/// first NUL, which a register from a ShaDa file can hold.
fn splice(buffer: LiveBuffer<'_>, n: i32, mut range: Range<usize>, with: &[u8]) {
    let text = memline::line_text(with);
    if text.len() < with.len() {
        range.end = usize::MAX;
    }
    memline::splice_line(&mut buffer.to_mut(), n, range, text);
}

#[inline]
fn save(buffer: LiveBuffer<'_>, a: i32, b: i32) -> bool {
    undo::undo_save(&mut buffer.to_mut(), a, b) != 0
}

#[inline]
fn save_cursor(view: CurrentView<'_>) -> bool {
    let line = view.window.cursor().line;
    save(view.buffer, if line > 0 { line - 1 } else { 0 }, line + 1)
}

#[inline]
fn splice_columns(buffer: LiveBuffer<'_>, line: i32, col: i32, old: i32, new: i32) {
    crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols(
        &mut buffer.to_mut(),
        line,
        col,
        old,
        new,
        1,
    );
}

#[inline]
fn splice_lines(
    start: (i32, i32),
    old_extent: (i32, i32),
    old_bytes: isize,
    new_extent: (i32, i32),
    new_bytes: isize,
) {
    use crate::storage::undo::extmark::Extent;
    let extent = |(rows, cols), bytes| Extent { rows, cols, bytes };
    if let Some(mut buf) = reovim_base::live_state::current_buffer_mut() {
        crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
            &mut buf,
            start.0,
            start.1,
            extent(old_extent, old_bytes),
            extent(new_extent, new_bytes),
            1,
        );
    }
}

#[inline]
fn changed_lines(first: i32, col: i32, last: i32, extra: i32) {
    change::views::lines_changed(curbuf_live(), first, col, last, extra, true);
}

pub(crate) use change::views::changed_bytes;

#[inline]
fn update_changes(line: i32, old: i64, new: i64) {
    if let Some(mut buffer) = reovim_base::live_state::current_buffer_mut() {
        crate::storage::updates::changes_live(&mut buffer, line, old, new);
    }
}

#[inline]
fn cmdmod_lockmarks() -> bool {
    crate::value::window::host::command_flags_val() & crate::value::window::LOCK_MARKS_FLAG != 0
}

struct BlockWidthScan {
    byte_offset: usize,
    virtual_col: i32,
    last_increment: i32,
    at_end: bool,
    ran: bool,
}

/// Walks `line`, line `n` with its NUL, 0 for text to put, up to screen column `limit_col`.
fn scan_block_columns(
    win: LiveWindow<'_>,
    n: i32,
    line: &[u8],
    limit_col: Option<i32>,
) -> BlockWidthScan {
    let mut cells = LineCells::new(win, n, line, 0);
    let mut virtual_col = 0;
    let mut last_increment = 0;
    let mut ran = false;
    while cells.byte() != 0 && limit_col.is_none_or(|col| virtual_col < col) {
        last_increment = cells.width(if limit_col.is_some() { virtual_col } else { 0 });
        virtual_col += last_increment;
        cells.advance();
        ran = true;
    }
    BlockWidthScan {
        byte_offset: cells.offset(),
        virtual_col,
        last_increment,
        at_end: cells.byte() == 0,
        ran,
    }
}

enum SpecRegFetch {
    Abort,
    NotSpecial,
    Owned(YankRegister),
}

fn fetch_spec_reg(name: i32) -> SpecRegFetch {
    match super::special_register(name, true) {
        super::SpecialRegister::Missing => SpecRegFetch::Abort,
        super::SpecialRegister::NotSpecial => SpecRegFetch::NotSpecial,
        super::SpecialRegister::Text(text) => {
            let (motion, lines) = build_special_register_lines(name, text.as_c_str().to_bytes());
            SpecRegFetch::Owned(YankRegister::new(motion, 0, 0, lines))
        }
    }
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
        text_col -= crate::value::mbyte::utf_head_off_slice(old, text_col as usize) as i32;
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
    before: usize,
    after: usize,
    yank: &'a [u8],
    count: i32,
    padding: usize,
    short: bool,
}

/// The text that a blockwise put adds to one line.
fn build_block_put_text(spec: BlockPutSpec<'_>) -> Vec<u8> {
    let repeat_count = spec.count.max(0) as usize;
    let room = repeat_count * (spec.yank.len() + spec.padding) + spec.before + spec.after;
    let mut out = Vec::with_capacity(room);
    out.resize(spec.before, b' ');
    for repeat in 0..repeat_count {
        out.extend_from_slice(spec.yank);
        if repeat + 1 < repeat_count || !spec.short {
            out.resize(out.len() + spec.padding, b' ');
        }
    }
    out.resize(out.len() + spec.after, b' ');
    out
}

/// How far the last byte of `text`, which ends at byte `end` of line `n`, is from the start of its
/// character. That is mostly an ASCII character, for which the line is not read.
fn last_head_offset(buffer: LiveBuffer<'_>, n: i32, text: &[u8], end: usize) -> i32 {
    if text.last().is_none_or(u8::is_ascii) {
        return 0;
    }
    crate::cursor::with_buf_line(buffer, n, |line| utf_head_off_slice(line, end - 1) as i32)
}

/// Pure Safe Rust builder for the appended tail line of a multi-line charwise put; like the
/// memline line it becomes, it ends at its first NUL.
fn build_charwise_tail_line(last_yank: &[u8], suffix: &[u8]) -> CString {
    let mut out = Vec::with_capacity(last_yank.len() + suffix.len() + 1);
    out.extend_from_slice(last_yank);
    out.extend_from_slice(suffix);
    if let Some(nul) = out.iter().position(|&b| b == 0) {
        out.truncate(nul);
    }
    CString::new(out).expect("tail line was cut at its first NUL")
}

/// The lines to put: those of a register, or texts of a caller that has no register.
#[derive(Clone, Copy)]
enum PutLines<'a> {
    Register(&'a [RegisterLine]),
    Texts(&'a [&'a [u8]]),
}

impl<'a> PutLines<'a> {
    fn len(self) -> usize {
        match self {
            Self::Register(lines) => lines.len(),
            Self::Texts(lines) => lines.len(),
        }
    }

    fn bytes(self, index: usize) -> &'a [u8] {
        match self {
            Self::Register(lines) => lines[index].as_bytes(),
            Self::Texts(lines) => lines[index],
        }
    }
}

impl memline::TerminatedLines for PutLines<'_> {
    #[inline]
    fn terminated<'b>(&'b self, index: usize, built: &'b mut memline::LineBuffer) -> &'b [u8] {
        match self {
            Self::Register(lines) => lines[index].as_c_str().to_bytes_with_nul(),
            Self::Texts(lines) => built.terminate(lines[index]),
        }
    }
}

/// What a put inserts: the lines with their type (0 characters, 1 lines, 2 a block) and, for a
/// block, the width minus one.
#[derive(Clone, Copy)]
struct PutText<'a> {
    motion: i32,
    width: i32,
    lines: PutLines<'a>,
}

impl<'a> PutText<'a> {
    fn of(register: &'a YankRegister) -> Self {
        Self {
            motion: register.motion,
            width: register.width,
            lines: PutLines::Register(register.lines()),
        }
    }
}

/// Computes `(last_line_size, total_splice_bytes)` of the lines of a put.
fn compute_put_splice_bytes(entries: PutLines<'_>) -> (i32, isize) {
    let Some(last) = entries.len().checked_sub(1) else {
        return (0, 0);
    };
    let head_bytes: isize = (0..last)
        .map(|index| entries.bytes(index).len() as isize + 1)
        .sum();
    let last_size = entries.bytes(last).len() as i32;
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

/// Build the type and the lines of a special or expression (`=`) register.
fn build_special_register_lines(name: i32, bytes: &[u8]) -> (i32, Vec<RegisterLine>) {
    if name == 61 {
        let (_, expr_motion) = expr_register_line_layout(bytes);
        let mut work = bytes.to_vec();
        let segments = split_expr_register_lines(&mut work);
        let lines = segments
            .into_iter()
            .map(|(offset, seg_len)| RegisterLine::new(&work[offset..offset + seg_len]))
            .collect();
        (expr_motion, lines)
    } else {
        (0, vec![RegisterLine::new(bytes)])
    }
}

/// Handle `p`/`P` from the `.` (last inserted text) register in Safe Rust.
fn put_dot_register(direction: i32, mut count: i32, flags: i32, ve: u32) {
    let command = dot_put_command(
        reovim_base::editor_globals::visual_active(),
        reovim_base::editor_globals::visual_mode(),
        flags,
        direction,
    );
    if flags & 8 != 0 {
        do_put(95, None, direction, 1, 8);
        buffer::reovim_stuff_char(command);
        while count > 0 {
            edit::text::reovim_stuff_inserted(0, 1, count != 1);
            if count != 1 {
                stuff_ascii_readbuff(b"\n ");
                buffer::reovim_stuff_char(21);
            }
            count -= 1;
        }
    } else {
        edit::text::reovim_stuff_inserted(command, count, false);
    }
    if flags & 2 != 0 {
        if flags & 8 != 0 {
            stuff_ascii_readbuff(b"j0");
        } else {
            let pos = cursor();
            let (past, at_end) = crate::cursor::with_buf_line(curbuf_ref(), pos.line, |bytes| {
                let col = (pos.col.max(0) as usize).min(bytes.len());
                let tail = &bytes[col..];
                let past = tail.is_empty();
                let at_end = !past && cluster_len(tail) >= tail.len();
                (past, at_end)
            });
            let eof = line_count() == pos.line && past;
            if ve == 4 || ve == 8 || !(at_end || eof) {
                buffer::reovim_stuff_char(108);
            }
        }
    } else if flags & 8 != 0 {
        stuff_ascii_readbuff(b"g'[");
    }
    if command == 97 {
        let line = cursor().line;
        save(curbuf_live(), line, line + 1);
    }
}

/// Blockwise (`motion == 2`) put in Safe Rust; returns updated `added` line count.
fn msgmore(added: i32) {
    crate::message::reovim_msgmore(added);
}

fn put_blockwise(
    entries: PutLines<'_>,
    width: i32,
    direction: i32,
    count: i32,
    flags: i32,
    ve: u32,
    mut added: i32,
) -> i32 {
    let win = curwin_ref();
    let first_line = cursor().line;
    let mut col = cursor().col;
    let mut increment = 0;
    let mut text_col = 0;
    let mut total = 0usize;
    let ch = character();
    let mut end_col = 0;

    if direction == 1 && ch != 0 {
        if ve == 4 {
            update_cursor(|pos| {
                crate::cursor::plines::vcol(win, pos, Some(&mut col), None, Some(&mut end_col));
            });
        } else {
            update_cursor(|pos| {
                crate::cursor::plines::vcol(win, pos, None, None, Some(&mut col));
            });
        }
        let pos = cursor();
        let step = crate::cursor::with_buf_line(curbuf_ref(), pos.line, |line_bytes| {
            let c = (pos.col.max(0) as usize).min(line_bytes.len());
            cluster_len(&line_bytes[c..]) as i32
        });
        update_cursor(|c| c.col += step);
        col += 1;
    } else {
        update_cursor(|pos| {
            crate::cursor::plines::vcol(win, pos, Some(&mut col), None, Some(&mut end_col));
        });
    }

    update_cursor(|c| {
        col += c.extra;
        if ve == 4 && (c.extra > 0 || end_col == c.col) {
            if direction == 1 && ch == 0 {
                col += 1;
            }
            if direction != 1 && ch != 0 && c.extra > 0 {
                c.col += 1;
            }
            if ch == 9 {
                if direction == -1 && c.col != 0 {
                    c.col -= 1;
                }
                if direction == 1 && col - 1 == end_col {
                    c.col += 1;
                }
            }
        }
        c.extra = 0;
    });

    let mut built = memline::LineBuffer::new();
    for index in 0..entries.len() {
        let mut appended = 0;
        let total_lines = line_count();
        if cursor().line > total_lines {
            if !memline::append_current_terminated(total_lines, b"\0") {
                break;
            }
            added += 1;
            appended = 1;
        }
        let cur_line = cursor().line;
        let scan = with_buf_line_cstr(curbuf_ref(), cur_line, |line| {
            scan_block_columns(win, cur_line, line, Some(col))
        });
        if scan.ran {
            increment = scan.last_increment;
        }
        text_col = scan.byte_offset as i32;
        let short = scan.virtual_col < col || (scan.virtual_col == col && scan.at_end);
        let padding = if flags & 64 == 0 {
            let entry = entries.terminated(index, &mut built);
            let entry_width = scan_block_columns(win, 0, entry, None).virtual_col;
            (width + 1 - entry_width).max(0)
        } else {
            0
        };
        let yank_slice = entries.bytes(index);
        let plan = crate::cursor::with_buf_line(curbuf_ref(), cur_line, |old| {
            compute_block_line_splice(old, text_col, scan.virtual_col, col, increment)
        });
        let BlockLineSplice {
            before,
            after,
            deleted,
            ..
        } = plan;
        if check_block_put_length(count, yank_slice.len() as i32, padding, before, after).is_none()
        {
            too_long();
            break;
        }
        text_col = plan.text_col;
        let inserted = build_block_put_text(BlockPutSpec {
            before: before as usize,
            after: after as usize,
            yank: yank_slice,
            count,
            padding: padding as usize,
            short,
        });
        total = inserted.len();
        let at = text_col as usize;
        splice(
            curbuf_live(),
            cur_line,
            at..at + deleted as usize,
            &inserted,
        );
        splice_columns(
            curbuf_live(),
            cur_line - 1,
            text_col,
            deleted,
            total as i32 + appended,
        );
        update_cursor(|c| {
            c.line += 1;
            if index == 0 {
                c.col += before;
            }
        });
    }

    changed_lines(
        first_line,
        0,
        op_start().line + entries.len() as i32 - added,
        added,
    );
    let mut end_pos = cursor();
    set_op_start(Position {
        line: first_line,
        ..end_pos
    });
    end_pos.line -= 1;
    end_pos.col = (text_col + total as i32 - 1).max(0);
    end_pos.extra = 0;
    set_op_end(end_pos);
    if flags & 2 != 0 {
        let mut new_cur = end_pos;
        new_cur.col = (new_cur.col + 1).min(line_len(new_cur.line));
        set_cursor(new_cur);
    } else {
        set_cursor_line(first_line);
    }
    added
}

/// Single-line charwise (`motion == 0 && entries.len() == 1`) put in Safe Rust.
fn put_charwise_single(
    mut view: CurrentView<'_>,
    entries: PutLines<'_>,
    mut number: i32,
    mut col: i32,
    count: i32,
    flags: i32,
) {
    let mut win = view.window;
    let yank_length = entries.bytes(0).len() as i32;
    let starting = number;
    let mut last = 0;
    let mut vcol = 0;
    let mut total = 0usize;
    let mut head_offset = 0;

    if reovim_base::editor_globals::visual_active() {
        let b = view.buffer;
        last = b
            .read(buf::VISUAL_END)
            .line
            .max(b.read(buf::VISUAL_START).line);
        if last > starting {
            let mut pos = Position {
                line: number,
                col,
                extra: 0,
            };
            crate::cursor::plines::vcol(win, &mut pos, None, Some(&mut vcol), None);
        }
    }

    if count == 0 || yank_length == 0 {
    } else if count > i32::MAX / yank_length {
        too_long();
    } else {
        total = count as usize * yank_length as usize;
        let text = match count {
            1 => Cow::Borrowed(entries.bytes(0)),
            _ => Cow::Owned(entries.bytes(0).repeat(count.max(0) as usize)),
        };
        loop {
            let old_length = crate::cursor::buf_line_len(view.buffer, number);
            if number > starting {
                let mut pos = Position {
                    line: number,
                    col: 0,
                    extra: 0,
                };
                col = if crate::cursor::reovim_getvpos(win, &mut pos, vcol) != 0 {
                    pos.col
                } else {
                    i32::MAX
                };
            }
            if reovim_base::editor_globals::visual_active() && col > old_length {
                number += 1;
                if number <= last {
                    continue;
                }
                break;
            }
            let at = col.max(0) as usize;
            splice(view.buffer, number, at..at, &text);
            head_offset = last_head_offset(view.buffer, number, &text, at + total);
            if number == view.window.cursor().line {
                crate::cursor::win_flags_and_not(win, VIEWPORT_CLEAR_MASK);
                with_cursor_mut(view.window, |c| c.col += total as i32 - 1);
            }
            changed_bytes(view, number, col);
            // Both tell listeners, which are scripts.
            view = view.again();
            splice_columns(view.buffer, number - 1, col, 0, total as i32);
            view = view.again();
            win = view.window;
            if reovim_base::editor_globals::visual_active() {
                number += 1;
            }
            if !reovim_base::editor_globals::visual_active() || number > last {
                break;
            }
        }
    }

    let mut end_pos = view.window.cursor();
    end_pos.col -= head_offset;
    view.buffer.to_mut().write(buf::OP_END, end_pos);
    if total != 0 && (reovim_base::editor_globals::restart_edit() != 0 || flags & 2 != 0) {
        with_cursor_mut(view.window, |c| c.col += 1);
    } else {
        with_cursor_mut(view.window, |c| c.col -= head_offset);
    }
}

struct MultiLinePutParams {
    motion: i32,
    direction: i32,
    count: i32,
    flags: i32,
    new_cursor: Position,
    number: i32,
    col: i32,
    split: i32,
    added: i32,
}

/// Multi-line charwise or linewise put in Safe Rust; returns updated `added` line count.
fn put_multiline_or_linewise(entries: PutLines<'_>, params: MultiLinePutParams) -> i32 {
    let MultiLinePutParams {
        motion,
        direction,
        count,
        flags,
        new_cursor,
        mut number,
        mut col,
        split,
        mut added,
    } = params;
    let size = entries.len();
    let mut new_line = new_cursor.line;
    let mut original_indent = 0;
    let mut indent_diff = 0;
    let mut first_indent = true;
    let mut length_diff = 0;
    if flags & 1 != 0 {
        original_indent = indent_options::get_indent();
    }

    'copies: for repeat in 1..=count {
        let mut index = 0;
        if motion == 0 {
            number = new_cursor.line;
            let last_bytes = entries.bytes(size - 1);
            let first_yank = entries.bytes(0);
            let split_col = col.max(0) as usize;
            let tail_line = crate::cursor::with_buf_line(curbuf_ref(), number, |old| {
                build_charwise_tail_line(last_bytes, old.get(split_col..).unwrap_or(&[]))
            });
            memline::append_current_terminated(number, tail_line.to_bytes_with_nul());
            new_line += 1;
            splice(curbuf_live(), number, split_col..usize::MAX, first_yank);
            set_cursor_line(number);
            index = 1;
        }
        if flags & 1 == 0 && index < size {
            let end_idx = if motion != 0 { size } else { size - 1 };
            if end_idx > index {
                let bulk = index..end_idx;
                let inserted = memline::append_current_lines(number, &entries, bulk.clone());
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
                if memline::append_current_lines(number, &entries, index..index + 1) == 0 {
                    break 'copies;
                }
                new_line += 1;
            }
            number += 1;
            added += 1;
            if flags & 1 != 0 {
                let old_pos = cursor();
                set_cursor_line(number);
                let is_last = repeat == count && index == size - 1;
                if is_last {
                    length_diff = line_len(number);
                }
                let first_byte = crate::cursor::with_buf_line(curbuf_ref(), number, |b| {
                    b.first().copied().unwrap_or(0)
                });
                let computed = compute_adjusted_put_indent(
                    first_byte,
                    indent_options::preprocs_left(),
                    &mut first_indent,
                    original_indent,
                    indent_options::get_indent(),
                    &mut indent_diff,
                );
                indent::reovim_set_indent(computed, 8);
                set_cursor(old_pos);
                if is_last {
                    length_diff -= line_len(number);
                }
            }
            index += 1;
        }
        let (last_size, bytes) = if motion == 0 || (motion == 1 && flags & 16 != 0) {
            compute_put_splice_bytes(entries)
        } else {
            (0, 0)
        };
        if motion == 0 {
            splice_lines(
                (new_cursor.line - 1, col),
                (0, 0),
                0,
                (size as i32 - 1, last_size),
                bytes,
            );
        } else if motion == 1 && flags & 16 != 0 {
            splice_lines(
                (new_cursor.line - 1, split),
                (0, 0),
                0,
                (size as i32 + 1, 0),
                bytes + 2,
            );
        }
        if repeat == 1 {
            new_line = number;
        }
    }

    if motion == 1 {
        let mut s = op_start();
        s.col = 0;
        if direction == 1 {
            s.line += 1;
        }
        set_op_start(s);
    }
    let mode = if motion == 1 && flags & 16 == 0 { 1 } else { 0 };
    crate::value::marks::reovim_mark_adjust(
        op_start().line + i32::from(motion == 0),
        i32::MAX,
        added,
        0,
        mode,
    );
    if motion == 0 {
        changed_lines(cursor().line, col, cursor().line + 1, added);
    } else {
        let start_line = op_start().line;
        changed_lines(start_line, 0, start_line, added);
    }

    let last_entry_bytes = entries.bytes(size - 1);
    col = (last_entry_bytes.len() as i32 - length_diff).max(0);
    let end_col = if col > 1 {
        let mut value = col - 1;
        if !last_entry_bytes.is_empty() {
            value -= utf_head_off_slice(last_entry_bytes, last_entry_bytes.len() - 1) as i32;
        }
        value
    } else {
        0
    };
    set_op_end(Position {
        line: new_line,
        col: end_col,
        ..op_end()
    });

    if flags & 4 != 0 {
        set_cursor_line(number);
        edit::motion::reovim_beginline(5);
    } else if flags & 2 != 0 {
        if motion == 1 {
            let total_lines = line_count();
            let target_line = if number >= total_lines {
                total_lines
            } else {
                number + 1
            };
            update_cursor(|c| {
                c.line = target_line;
                c.col = 0;
            });
        } else {
            let target = Position {
                line: new_line,
                col,
                ..cursor()
            };
            set_cursor(target);
            let mut end_pos = target;
            if col > 1 {
                end_pos.col = col - 1;
            }
            set_op_end(end_pos);
        }
    } else if motion == 1 {
        update_cursor(|c| {
            c.col = 0;
            if direction == 1 {
                c.line += 1;
            }
        });
        edit::motion::reovim_beginline(5);
    } else {
        set_cursor(new_cursor);
    }
    added
}

/// Puts `register`, or the register `name` when there is none.
pub fn do_put(name: i32, register: Option<&YankRegister>, direction: i32, count: i32, flags: i32) {
    put(name, register.map(PutText::of), direction, count, flags);
}

/// Puts `lines` once, as if a register of the type `motion` and the width `width` held them.
pub fn put_texts(lines: &[&[u8]], motion: i32, width: i32, direction: i32, flags: i32) {
    let text = PutText {
        motion,
        width,
        lines: PutLines::Texts(lines),
    };
    put(0, Some(text), direction, 1, flags);
}

fn put(name: i32, text: Option<PutText<'_>>, mut direction: i32, count: i32, flags: i32) {
    // Everything below that can run a script is followed by `again()`.
    let mut view = CurrentView::get();
    let original_start = view.buffer.read(buf::OP_START);
    let original_end = view.buffer.read(buf::OP_END);
    let ve = view.window.virtual_edit_flags();
    if crate::input::complete::preinsert_effect_in(view.window) {
        crate::input::complete::reovim_ins_compl_delete(false);
        view = view.again();
    }
    set_op_area(view, view.window.cursor());
    if name == 46 && text.is_none() {
        put_dot_register(direction, count, flags, ve);
        return;
    }

    let special = if text.is_none() {
        match fetch_spec_reg(name) {
            SpecRegFetch::Abort => return,
            SpecRegFetch::NotSpecial => None,
            SpecRegFetch::Owned(special) => Some(special),
        }
    } else {
        None
    };
    view = view.again();

    let cur_line = view.window.cursor().line;
    if view.buffer.read(buf::TERMINAL).is_none() {
        if !save(view.buffer, cur_line, cur_line + 1) {
            return;
        }
        view = view.again();
    }

    // What runs during the put may write the register: its text is held until the end. Saving for
    // undo runs such things too, so the register is looked up after it.
    let held;
    let text = match text.or(special.as_ref().map(PutText::of)) {
        Some(text) => text,
        None => {
            held = registers::get(super::yank_register(name, 0));
            PutText::of(&held)
        }
    };
    let (mut motion, width, entries) = (text.motion, text.width, text.lines);

    let mut added = 0;
    let mut split = 0;
    'body: {
        if view.buffer.read(buf::TERMINAL).is_some() {
            match entries {
                PutLines::Register(lines) => terminal_paste(count, lines),
                PutLines::Texts(texts) => {
                    let lines = texts.iter().map(|text| RegisterLine::new(text));
                    terminal_paste(count, &lines.collect::<Vec<_>>());
                }
            }
            break 'body;
        }
        if motion == 1 {
            if flags & 16 != 0 {
                if !save_cursor(view) {
                    break 'body;
                }
                view = view.again();
                let pos = view.window.cursor();
                let (split_idx, tail_buf) =
                    crate::cursor::with_buf_line(view.buffer, pos.line, |cur_slice| {
                        let orig_col = (pos.col.max(0) as usize).min(cur_slice.len());
                        let mut split_idx = orig_col;
                        if direction == 1 && split_idx < cur_slice.len() {
                            split_idx = (split_idx + cluster_len(&cur_slice[split_idx..]))
                                .min(cur_slice.len());
                        }
                        (
                            split_idx,
                            build_charwise_tail_line(&[], &cur_slice[split_idx..]),
                        )
                    });
                split = split_idx as i32;
                memline::append_current_terminated(pos.line, tail_buf.to_bytes_with_nul());
                splice(curbuf_live(), pos.line, split_idx..usize::MAX, b"");
                added += 1;
                direction = 1;
                update_changes(pos.line, 1, 1);
                view = view.again();
            }
            if flags & 32 != 0 {
                let end = view.buffer.read(buf::VISUAL_END);
                view.window.to_mut().set_cursor(end);
                direction = 1;
            }
            set_op_area(view, view.window.cursor());
        }
        if flags & 8 != 0 {
            motion = 1;
        }
        if entries.len() == 0 {
            empty_register(name);
            break 'body;
        }
        // The cursor is in line 0 only until the first window shows its buffer. nvim ends there when it puts
        // a block, or lines in front of the cursor.
        if view.window.cursor().line == 0 && (motion == 2 || motion == 1 && direction == -1) {
            set_cursor_line(1);
        }
        if motion == 2 {
            let cur = cursor();
            let bottom = (cur.line + entries.len() as i32 + 1).min(line_count() + 1);
            if !save(curbuf_live(), cur.line - 1, bottom) {
                break 'body;
            }
        } else if motion == 1 {
            let mut number = cursor().line;
            if let Some((first, last)) = crate::fold::closed_fold(curwin_live(), number) {
                number = if direction == -1 { first } else { last };
            }
            if direction == 1 {
                number += 1;
            }
            let saved = if is_buffer_empty() {
                save(curbuf_live(), 0, 2)
            } else {
                save(curbuf_live(), number - 1, number)
            };
            if !saved {
                break 'body;
            }
            let target_line = if direction == 1 { number - 1 } else { number };
            set_cursor_line(target_line);
            set_op_start(cursor());
        } else if !save_cursor(view) {
            break 'body;
        }
        view = view.again();

        if ve == 4 && motion == 0 {
            if crate::cursor::gchar_cursor_in(view) == 9 {
                let virtual_col = crate::cursor::retired::entry_getviscol();
                let should_advance = if direction == 1 {
                    curbuf_live().tab_cells(virtual_col) != 1
                } else {
                    cursor().extra > 0
                };
                if should_advance {
                    crate::cursor::retired::entry_coladvance_force(virtual_col);
                } else {
                    update_cursor(|c| c.extra = 0);
                }
            } else if cursor().extra > 0 || character() == 0 {
                crate::cursor::retired::entry_coladvance_force(
                    crate::cursor::retired::entry_getviscol() + i32::from(direction == 1),
                );
            }
            view = view.again();
        }

        if motion == 2 {
            added = put_blockwise(entries, width, direction, count, flags, ve, added);
        } else {
            let Position {
                line: mut number,
                mut col,
                ..
            } = view.window.cursor();
            let yank_length = entries.bytes(0).len() as i32;
            if motion == 0 {
                if direction == 1 {
                    let pos = view.window.cursor();
                    let (ascii, mut bytes) =
                        crate::cursor::with_buf_line(view.buffer, pos.line, |line_bytes| {
                            let c = (pos.col.max(0) as usize).min(line_bytes.len());
                            let here = &line_bytes[c..];
                            let ascii = here.first().is_none_or(u8::is_ascii);
                            (ascii, cluster_len(here) as i32)
                        });
                    // The bytes C0 80 are a NUL too, and the text goes in front of it.
                    if !ascii && crate::cursor::gchar_cursor_in(view) == 0 {
                        bytes = 0;
                    }
                    col += bytes;
                    if yank_length != 0 && bytes != 0 {
                        with_cursor_mut(view.window, |c| c.col += bytes);
                        let mut end = view.buffer.read(buf::OP_END);
                        end.col += bytes;
                        view.buffer.to_mut().write(buf::OP_END, end);
                    }
                }
                let start = view.window.cursor();
                view.buffer.to_mut().write(buf::OP_START, start);
            } else if direction == -1 {
                number -= 1;
            }
            let new_cursor = view.window.cursor();
            if motion == 0 && entries.len() == 1 {
                put_charwise_single(view, entries, number, col, count, flags);
            } else {
                added = put_multiline_or_linewise(
                    entries,
                    MultiLinePutParams {
                        motion,
                        direction,
                        count,
                        flags,
                        new_cursor,
                        number,
                        col,
                        split,
                        added,
                    },
                );
            }
        }

        msgmore(added);
        view = view.again();
        view.window.to_mut().write(win::SET_CURSWANT, 1);
        let cur_pos = view.window.cursor();
        let len = crate::cursor::buf_line_len(view.buffer, cur_pos.line);
        if cur_pos.col > len {
            let (clamped_col, extra) = clamp_put_cursor_col(cur_pos.col, len, ve);
            with_cursor_mut(view.window, |c| {
                if ve == 4 {
                    c.extra = extra;
                }
                c.col = clamped_col;
            });
        }
    }

    let view = view.again();
    if cmdmod_lockmarks() {
        let mut buffer = view.buffer.to_mut();
        buffer.write(buf::OP_START, original_start);
        buffer.write(buf::OP_END, original_end);
    }
    if view.buffer.read(buf::TERMINAL).is_none() {
        reovim_base::editor_globals::set_visual_active(false);
    }
    adjust_eol(view);
}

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
        // Overshot a character of several code points -> walk back to its first one
        assert_eq!(
            compute_block_line_splice("a👍🏽b".as_bytes(), 9, 3, 2, 2).text_col,
            1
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
        let spec = |before, after, padding, short| BlockPutSpec {
            before,
            after,
            yank: b"XY",
            count: 2,
            padding,
            short,
        };
        assert_eq!(build_block_put_text(spec(1, 2, 1, false)), b" XY XY   ");
        // A line that ends at the block gets no padding after the last repeat.
        assert_eq!(build_block_put_text(spec(1, 0, 2, true)), b" XY  XY");

        assert_eq!(
            build_charwise_tail_line(b"tail", b"rest").as_bytes(),
            b"tailrest"
        );
        assert_eq!(
            build_charwise_tail_line(b"ta\0il", b"rest").as_bytes(),
            b"ta"
        );

        let entries = [&b"abc"[..], b"defgh", b"ij"].map(RegisterLine::new);
        assert_eq!(
            compute_put_splice_bytes(PutLines::Register(&entries)),
            (2, 12)
        );
        assert_eq!(compute_put_splice_bytes(PutLines::Texts(&[])), (0, 0));
    }

    #[test]
    fn special_register_lines_handles_expr_and_plain_registers() {
        let special = |name, bytes: &[u8]| {
            let (motion, lines) = build_special_register_lines(name, bytes);
            let lines: Vec<_> = lines.iter().map(|line| line.as_bytes().to_vec()).collect();
            (motion, lines)
        };
        assert_eq!(
            special(61, b"foo\nbar\n"),
            (1, vec![b"foo".to_vec(), b"bar".to_vec()])
        );
        assert_eq!(special(61, b"single"), (0, vec![b"single".to_vec()]));
        assert_eq!(special(37, b"file.rs"), (0, vec![b"file.rs".to_vec()]));
    }
}
