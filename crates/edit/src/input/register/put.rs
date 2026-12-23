//! Character, line and block puts own their mutation sequence in Rust.
use super::YankRegister;
use crate::{
    decoration::ApiString,
    input::{buffer, edit, edit::lifecycle::cursor_character as character},
    storage::{change, memline, undo},
    value::{
        indent, indent_options,
        mbyte::{Position, utf_head_off_slice},
        operators::{XmallocLineBuf, reovim_adjust_cursor_eol as adjust_eol},
    },
};
use core::{ffi::CStr, ptr};
use reovim_state::typed_refs::{
    BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut,
    WindowRef, buf, win,
};
use std::ffi::CString;

const BUF_VISUAL_START: FieldOffset<BufferTag, Position> =
    FieldOffset::new(super::retired::BUF_VISUAL_START);
const BUF_VISUAL_END: FieldOffset<BufferTag, Position> =
    FieldOffset::new(super::retired::BUF_VISUAL_END);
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
fn curwin_ref() -> WindowRef {
    curwin_live().raw()
}

#[inline]
fn curbuf_ref() -> BufferRef {
    curbuf_live().raw()
}

#[inline]
fn cursor_pos() -> Position {
    curwin_live().read(win::CURSOR)
}

#[inline]
fn set_cursor_pos(pos: Position) {
    curwin_live_mut().write(win::CURSOR, pos);
}

#[inline]
fn with_cursor_mut<R>(f: impl FnOnce(&mut Position) -> R) -> R {
    let mut live = curwin_live_mut();
    let mut pos = live.read(win::CURSOR);
    let out = f(&mut pos);
    live.write(win::CURSOR, pos);
    out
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
    !curbuf_live().read(buf::TERMINAL).is_null()
}

#[inline]
fn is_buffer_empty() -> bool {
    curbuf_live().line_count() == 1 && line_len(1) == 0
}

#[inline]
fn stuff_ascii_readbuff(bytes: &[u8]) {
    for &b in bytes {
        buffer::reovim_stuffcharReadbuff(i32::from(b));
    }
}

#[inline]
fn terminal_paste(count: i32, lines: &[ApiString]) {
    // SAFETY: `lines` slice is valid for `lines.len()` entries; terminal paste API is live.
    unsafe {
        crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_paste(count, lines.as_ptr(), lines.len())
    }
}

#[inline]
fn virtual_flags() -> u32 {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live `win_T`.
    unsafe { crate::options::lifecycle::reovim_get_ve_flags(curwin_live().as_ptr()) }
}

#[inline]
fn empty_register(name: i32) {
    // SAFETY: Single-threaded editor runtime; error reporting globals are live.
    unsafe {
        let text = if name == 0 {
            c"\"".as_ptr().cast()
        } else {
            crate::message::translated(
                name,
                false,
                reovim_base::typed_refs::buffer_file_format(
                    crate::value::window::host::curbuf_live(),
                ),
            )
        };
        crate::message::typed_error(c"E353: Nothing in register %s".as_ptr().cast(), text, false)
    }
}

#[inline]
fn too_long() {
    // SAFETY: Single-threaded editor runtime; static error message global is live.
    unsafe {
        crate::message::reovim_emsg((crate::input::prompt::prompt_hf::translate)(
            reovim_base::errors::E_RESULTING_TEXT_TOO_LONG
                .as_ptr()
                .cast(),
        ));
    }
}

#[inline]
fn cluster_len(bytes: &[u8]) -> usize {
    let Ok(len) = i32::try_from(bytes.len()) else {
        return 0;
    };
    if len == 0 {
        return 0;
    }
    // SAFETY: `bytes` is readable for `len` bytes and `utf_composinglike` is the live host callback.
    let n = unsafe {
        crate::grapheme::reovim_utfc_ptr2len_len(
            bytes.as_ptr(),
            len,
            crate::value::mbyte::retired::utf_composinglike,
        )
    };
    n.max(0) as usize
}

#[inline]
fn append_lines(after_line: i32, lines: &[&CStr]) -> usize {
    if lines.is_empty() {
        return 0;
    }
    // SAFETY: `curbuf` is live on the editor thread.
    unsafe { memline::reovim_ml_append_bulk_lines(curbuf_live().as_ptr(), after_line, lines, 0) }
}

#[inline]
fn append_one(after_line: i32, line: &CStr) -> i32 {
    append_lines(after_line, &[line]) as i32
}

#[inline]
fn append_entry(after_line: i32, entry: &ApiString) -> i32 {
    append_one(after_line, api_entry_cstr(entry))
}

#[inline]
fn replace(n: i32, line: XmallocLineBuf) {
    let raw = line.into_xmalloc_cstr();
    // SAFETY: `raw` is a fresh xmalloc-owned NUL-terminated line transferred to `ml_replace`.
    unsafe {
        memline::reovim_ml_replace_current(n, raw, false);
    }
}

#[inline]
fn save(a: i32, b: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` undo state is live.
    unsafe { undo::reovim_undo_save_current(a, b) != 0 }
}

#[inline]
fn save_cursor() -> bool {
    let line = cursor_pos().line;
    save(if line > 0 { line - 1 } else { 0 }, line + 1)
}

#[inline]
fn splice_columns(line: i32, col: i32, old: i32, new: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` extmark state is live.
    unsafe {
        crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols(
            curbuf_live().as_ptr(),
            line,
            col,
            old,
            new,
            1,
        )
    }
}

#[inline]
fn splice_lines(
    start: (i32, i32),
    old_extent: (i32, i32),
    old_bytes: isize,
    new_extent: (i32, i32),
    new_bytes: isize,
) {
    // SAFETY: Single-threaded editor runtime; `curbuf` extmark state is live.
    unsafe {
        crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
            curbuf_live().as_ptr(),
            start.0,
            start.1,
            old_extent.0,
            old_extent.1,
            old_bytes,
            new_extent.0,
            new_extent.1,
            new_bytes,
            1,
        )
    }
}

#[inline]
fn changed_lines(first: i32, col: i32, last: i32, extra: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` change tracking is live.
    unsafe {
        change::views::reovim_change_lines(curbuf_live().as_ptr(), first, col, last, extra, true)
    }
}

#[inline]
fn changed_bytes(line: i32, col: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` change tracking is live.
    unsafe { change::views::reovim_change_bytes(line, col) }
}

#[inline]
fn update_changes(line: i32, old: i64, new: i64) {
    // SAFETY: Single-threaded editor runtime; `curbuf` change listeners are live.
    unsafe {
        crate::storage::updates::reovim_update_changes(curbuf_live().as_ptr(), line, old, new)
    }
}

#[inline]
fn cmdmod_lockmarks() -> bool {
    // SAFETY: Single-threaded editor runtime; `cmdmod` starts with `cmod_flags: i32`.
    unsafe {
        *crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<i32>()
            & 0x800
            != 0
    }
}

#[inline]
fn tabstop_padding_at(col: i32) -> i32 {
    let b = curbuf_live();
    let ts = b.read(buf::TABSTOP_VALUE);
    let vts = b.read(buf::TABSTOPS);
    // SAFETY: Single-threaded editor runtime; `b_p_vts_array` is null or a valid vartabstop array.
    unsafe { crate::render::reovim_tabstop_padding(col, ts, vts) }
}

#[inline]
/// A register entry's bytes including its NUL terminator.
fn api_entry_with_nul(entry: &ApiString) -> &[u8] {
    if entry.data.is_null() {
        return b"\0";
    }
    // SAFETY: Non-null register `ApiString` entries hold `size` bytes plus a NUL terminator.
    unsafe { core::slice::from_raw_parts(entry.data, entry.size + 1) }
}
/// A register entry as a C string; the line ends at its first NUL, as memline readers see it.
fn api_entry_cstr(entry: &ApiString) -> &CStr {
    CStr::from_bytes_until_nul(api_entry_with_nul(entry)).unwrap_or(c"")
}
fn api_entry_bytes(entry: &ApiString) -> &[u8] {
    let with_nul = api_entry_with_nul(entry);
    &with_nul[..with_nul.len() - 1]
}

struct BlockWidthScan {
    byte_offset: usize,
    virtual_col: i32,
    last_increment: i32,
    at_end: bool,
    ran: bool,
}

enum BlockScanTarget<'a> {
    CurbufLine { line: i32, limit_col: i32 },
    ApiEntry(&'a ApiString),
}

fn scan_block_columns(
    win: WindowRef,
    context: &mut crate::decoration::CharacterSizeContext,
    target: BlockScanTarget<'_>,
) -> BlockWidthScan {
    let (line_num, limit_col) = match target {
        BlockScanTarget::CurbufLine { line, limit_col } => (line, Some(limit_col)),
        BlockScanTarget::ApiEntry(_) => (0, None),
    };
    // SAFETY: `ml_get` and `ApiString::data` yield null or NUL-terminated lines on the editor thread;
    // `win` is a live `WindowRef` and `chartab` is the 256-byte global character-width table.
    unsafe {
        let text = match target {
            BlockScanTarget::CurbufLine { line, .. } => memline::reovim_ml_get(line),
            BlockScanTarget::ApiEntry(entry) => entry.data,
        };
        if text.is_null() {
            return BlockWidthScan {
                byte_offset: 0,
                virtual_col: 0,
                last_increment: 0,
                at_end: true,
                ran: false,
            };
        }
        let mut info = crate::render::char_info(text);
        let mut virtual_col = 0;
        let mut last_increment = 0;
        let mut ran = false;
        if limit_col.is_none_or(|col| col > 0) && *info.ptr != 0 {
            let typ = crate::cursor::plines::init(context, win, line_num, text);
            let chartab = crate::value::expression::text::chartab();
            while *info.ptr != 0 && limit_col.is_none_or(|col| virtual_col < col) {
                let col_arg = if limit_col.is_some() { virtual_col } else { 0 };
                last_increment = if typ && *info.ptr < 128 && *info.ptr != 9 {
                    i32::from(*chartab.add(*info.ptr as usize) & 7)
                } else {
                    crate::cursor::plines::size_decoded(context, typ, info, col_arg).width
                };
                virtual_col += last_increment;
                info = crate::cursor::plines::next(info);
                ran = true;
            }
        }
        BlockWidthScan {
            byte_offset: info.ptr.offset_from(text) as usize,
            virtual_col,
            last_increment,
            at_end: *info.ptr == 0,
            ran,
        }
    }
}

enum SpecRegFetch {
    Abort,
    NotSpecial,
    Owned {
        motion: i32,
        width: i32,
        lines: Vec<Vec<u8>>,
    },
}

fn fetch_spec_reg(name: i32) -> SpecRegFetch {
    let mut data: *mut u8 = ptr::null_mut();
    let mut allocated = false;
    // SAFETY: `data` and `allocated` are valid out-parameters; returned pointer is NUL-terminated
    // and freed via `crate::input::free` when `allocated` is true.
    unsafe {
        if super::reovim_get_spec_reg(name, &mut data, &mut allocated, true) && data.is_null() {
            return SpecRegFetch::Abort;
        }
        if data.is_null() {
            return SpecRegFetch::NotSpecial;
        }
        let bytes = CStr::from_ptr(data.cast()).to_bytes();
        let (motion, lines) = build_special_register_lines(name, bytes);
        if allocated {
            crate::input::free(data.cast());
        }
        SpecRegFetch::Owned {
            motion,
            width: 0,
            lines,
        }
    }
}

fn read_yank_register_entries<'a>(
    name: i32,
    reg: Option<ptr::NonNull<YankRegister>>,
) -> (i32, i32, &'a [ApiString]) {
    let reg_ptr = reg.map_or_else(
        || super::reovim_get_yank_register(name, 0),
        ptr::NonNull::as_ptr,
    );
    // SAFETY: `reg_ptr` is a live `YankRegister` whose `lines` array is valid for `count` entries.
    unsafe {
        let motion = (*reg_ptr).motion;
        let width = (*reg_ptr).width;
        let count = (*reg_ptr).count;
        let lines = (*reg_ptr).lines;
        let entries = if count == 0 || lines.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(lines, count)
        };
        (motion, width, entries)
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

/// Build NUL-terminated line buffers for a special or expression (`=`) register.
fn build_special_register_lines(name: i32, bytes: &[u8]) -> (i32, Vec<Vec<u8>>) {
    if name == 61 {
        let (_, expr_motion) = expr_register_line_layout(bytes);
        let mut work = bytes.to_vec();
        let segments = split_expr_register_lines(&mut work);
        let lines = segments
            .into_iter()
            .map(|(offset, seg_len)| {
                let mut line = Vec::with_capacity(seg_len + 1);
                line.extend_from_slice(&work[offset..offset + seg_len]);
                line.push(0);
                line
            })
            .collect();
        (expr_motion, lines)
    } else {
        let mut line = Vec::with_capacity(bytes.len() + 1);
        line.extend_from_slice(bytes);
        line.push(0);
        (0, vec![line])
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
        do_put_inner(95, None, direction, 1, 8);
        buffer::reovim_stuffcharReadbuff(command);
        while count > 0 {
            edit::text::reovim_stuff_inserted(0, 1, i32::from(count != 1));
            if count != 1 {
                stuff_ascii_readbuff(b"\n ");
                buffer::reovim_stuffcharReadbuff(21);
            }
            count -= 1;
        }
    } else {
        edit::text::reovim_stuff_inserted(command, count, 0);
    }
    if flags & 2 != 0 {
        if flags & 8 != 0 {
            stuff_ascii_readbuff(b"j0");
        } else {
            let pos = cursor_pos();
            let (past, at_end) = crate::cursor::with_buf_line(curbuf_ref(), pos.line, |bytes| {
                let col = (pos.col.max(0) as usize).min(bytes.len());
                let tail = &bytes[col..];
                let past = tail.is_empty();
                let at_end = !past && cluster_len(tail) >= tail.len();
                (past, at_end)
            });
            let eof = line_count() == pos.line && past;
            if ve == 4 || ve == 8 || !(at_end || eof) {
                buffer::reovim_stuffcharReadbuff(108);
            }
        }
    } else if flags & 8 != 0 {
        stuff_ascii_readbuff(b"g'[");
    }
    if command == 97 {
        let line = cursor_pos().line;
        save(line, line + 1);
    }
}

/// Blockwise (`motion == 2`) put in Safe Rust; returns updated `added` line count.
fn get_viscol() -> i32 {
    // SAFETY: `entry_getviscol` reads live cursor/window state on the main editor thread.
    unsafe { crate::cursor::retired::entry_getviscol() }
}

fn coladvance_force(vcol: i32) {
    // SAFETY: `entry_coladvance_force` updates the live cursor on the main editor thread.
    unsafe { crate::cursor::retired::entry_coladvance_force(vcol) };
}

fn msgmore(added: i32) {
    // SAFETY: `reovim_msgmore` emits a status message on the main editor thread.
    unsafe { crate::message::reovim_msgmore(added) };
}

fn put_blockwise(
    entries: &[ApiString],
    width: i32,
    direction: i32,
    count: i32,
    flags: i32,
    ve: u32,
    mut added: i32,
) -> i32 {
    let win = curwin_ref();
    let first_line = cursor_pos().line;
    let mut col = cursor_pos().col;
    let mut increment = 0;
    let mut text_col = 0;
    let mut total = 0usize;
    let ch = character();
    let mut end_col = 0;

    if direction == 1 && ch != 0 {
        if ve == 4 {
            with_cursor_mut(|pos| {
                crate::cursor::plines::vcol(win, pos, Some(&mut col), None, Some(&mut end_col));
            });
        } else {
            with_cursor_mut(|pos| {
                crate::cursor::plines::vcol(win, pos, None, None, Some(&mut col));
            });
        }
        let pos = cursor_pos();
        let step = crate::cursor::with_buf_line(curbuf_ref(), pos.line, |line_bytes| {
            let c = (pos.col.max(0) as usize).min(line_bytes.len());
            cluster_len(&line_bytes[c..]) as i32
        });
        with_cursor_mut(|c| c.col += step);
        col += 1;
    } else {
        with_cursor_mut(|pos| {
            crate::cursor::plines::vcol(win, pos, Some(&mut col), None, Some(&mut end_col));
        });
    }

    with_cursor_mut(|c| {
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

    let mut context = crate::input::empty_character_size_context();
    for (index, bytes) in entries.iter().enumerate() {
        let mut appended = 0;
        let total_lines = line_count();
        if cursor_pos().line > total_lines {
            if append_one(total_lines, c"") == 0 {
                break;
            }
            added += 1;
            appended = 1;
        }
        let cur_line = cursor_pos().line;
        let scan = scan_block_columns(
            win,
            &mut context,
            BlockScanTarget::CurbufLine {
                line: cur_line,
                limit_col: col,
            },
        );
        if scan.ran {
            increment = scan.last_increment;
        }
        text_col = scan.byte_offset as i32;
        let short = scan.virtual_col < col || (scan.virtual_col == col && scan.at_end);
        let padding = if flags & 64 == 0 {
            let entry_width =
                scan_block_columns(win, &mut context, BlockScanTarget::ApiEntry(bytes)).virtual_col;
            (width + 1 - entry_width).max(0)
        } else {
            0
        };
        let yank_slice = api_entry_bytes(bytes);
        let built_line = crate::cursor::with_buf_line(curbuf_ref(), cur_line, |old_slice| {
            let splice_plan =
                compute_block_line_splice(old_slice, text_col, scan.virtual_col, col, increment);
            check_block_put_length(
                count,
                yank_slice.len() as i32,
                padding,
                splice_plan.before,
                splice_plan.after,
            )
            .map(|_| {
                let (built, inserted) = build_block_put_line(
                    old_slice,
                    BlockPutSpec {
                        text_col: splice_plan.text_col as usize,
                        deleted: splice_plan.deleted as usize,
                        before: splice_plan.before as usize,
                        after: splice_plan.after as usize,
                        yank: yank_slice,
                        count,
                        padding: padding as usize,
                        short,
                    },
                );
                (
                    splice_plan.text_col,
                    splice_plan.deleted,
                    splice_plan.before,
                    built,
                    inserted,
                )
            })
        });
        let Some((plan_text_col, deleted, before, built, inserted)) = built_line else {
            too_long();
            break;
        };
        text_col = plan_text_col;
        total = inserted;
        replace(cur_line, built);
        splice_columns(cur_line - 1, text_col, deleted, total as i32 + appended);
        with_cursor_mut(|c| {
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
    let mut end_pos = cursor_pos();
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
        set_cursor_pos(new_cur);
    } else {
        with_cursor_mut(|c| c.line = first_line);
    }
    added
}

/// Single-line charwise (`motion == 0 && entries.len() == 1`) put in Safe Rust.
fn put_charwise_single(
    entries: &[ApiString],
    mut number: i32,
    mut col: i32,
    count: i32,
    flags: i32,
) {
    let win = curwin_ref();
    let yank_length = entries[0].size as i32;
    let starting = number;
    let mut last = 0;
    let mut vcol = 0;
    let mut total = 0usize;
    let mut head_offset = 0;

    if reovim_base::editor_globals::visual_active() {
        let b = curbuf_live();
        last = b
            .read(BUF_VISUAL_END)
            .line
            .max(b.read(BUF_VISUAL_START).line);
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
        let yank_slice = api_entry_bytes(&entries[0]);
        loop {
            let old_length = line_len(number);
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
            let built = crate::cursor::with_buf_line(curbuf_ref(), number, |old_slice| {
                build_charwise_single_put_line(old_slice, col.max(0) as usize, yank_slice, count)
            });
            head_offset =
                utf_head_off_slice(built.as_slice(), col.max(0) as usize + total - 1) as i32;
            replace(number, built);
            if number == cursor_pos().line {
                crate::cursor::win_flags_and_not(win, VIEWPORT_CLEAR_MASK);
                with_cursor_mut(|c| c.col += total as i32 - 1);
            }
            changed_bytes(number, col);
            splice_columns(number - 1, col, 0, total as i32);
            if reovim_base::editor_globals::visual_active() {
                number += 1;
            }
            if !reovim_base::editor_globals::visual_active() || number > last {
                break;
            }
        }
    }

    let mut end_pos = cursor_pos();
    end_pos.col -= head_offset;
    set_op_end(end_pos);
    if total != 0 && (reovim_base::editor_globals::restart_edit() != 0 || flags & 2 != 0) {
        with_cursor_mut(|c| c.col += 1);
    } else {
        with_cursor_mut(|c| c.col -= head_offset);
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
fn put_multiline_or_linewise(entries: &[ApiString], params: MultiLinePutParams) -> i32 {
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
            let last_bytes = api_entry_bytes(&entries[size - 1]);
            let first_yank = api_entry_bytes(&entries[0]);
            let (tail_line, head_line) =
                crate::cursor::with_buf_line(curbuf_ref(), number, |old_bytes| {
                    let split_col = (col.max(0) as usize).min(old_bytes.len());
                    (
                        build_charwise_tail_line(last_bytes, &old_bytes[split_col..]),
                        build_charwise_head_line(&old_bytes[..split_col], first_yank),
                    )
                });
            append_one(number, &tail_line);
            new_line += 1;
            replace(number, head_line);
            with_cursor_mut(|c| c.line = number);
            index = 1;
        }
        if flags & 1 == 0 && index < size {
            let end_idx = if motion != 0 { size } else { size - 1 };
            if end_idx > index {
                let bulk: Vec<&CStr> = entries[index..end_idx].iter().map(api_entry_cstr).collect();
                let inserted = append_lines(number, &bulk);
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
                if append_entry(number, &entries[index]) == 0 {
                    break 'copies;
                }
                new_line += 1;
            }
            number += 1;
            added += 1;
            if flags & 1 != 0 {
                let old_pos = cursor_pos();
                with_cursor_mut(|c| c.line = number);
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
                set_cursor_pos(old_pos);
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
        changed_lines(cursor_pos().line, col, cursor_pos().line + 1, added);
    } else {
        let start_line = op_start().line;
        changed_lines(start_line, 0, start_line, added);
    }

    let last_entry_bytes = api_entry_bytes(&entries[size - 1]);
    col = (entries[size - 1].size as i32 - length_diff).max(0);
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
        with_cursor_mut(|c| c.line = number);
        edit::motion::reovim_beginline(5);
    } else if flags & 2 != 0 {
        if motion == 1 {
            let total_lines = line_count();
            let target_line = if number >= total_lines {
                total_lines
            } else {
                number + 1
            };
            with_cursor_mut(|c| {
                c.line = target_line;
                c.col = 0;
            });
        } else {
            let target = Position {
                line: new_line,
                col,
                ..cursor_pos()
            };
            set_cursor_pos(target);
            let mut end_pos = target;
            if col > 1 {
                end_pos.col = col - 1;
            }
            set_op_end(end_pos);
        }
    } else if motion == 1 {
        with_cursor_mut(|c| {
            c.col = 0;
            if direction == 1 {
                c.line += 1;
            }
        });
        edit::motion::reovim_beginline(5);
    } else {
        set_cursor_pos(new_cursor);
    }
    added
}

fn do_put_inner(
    name: i32,
    reg: Option<ptr::NonNull<YankRegister>>,
    mut direction: i32,
    count: i32,
    flags: i32,
) {
    let original_start = op_start();
    let original_end = op_end();
    let ve = virtual_flags();
    if crate::input::complete::tail::reovim_ins_compl_preinsert_effect() {
        crate::input::complete::reovim_ins_compl_delete(false);
    }
    let cur = cursor_pos();
    set_op_start(cur);
    set_op_end(cur);
    if name == 46 && reg.is_none() {
        put_dot_register(direction, count, flags, ve);
        return;
    }

    let mut spec_lines: Vec<Vec<u8>> = Vec::new();
    let spec_meta = if reg.is_none() {
        match fetch_spec_reg(name) {
            SpecRegFetch::Abort => return,
            SpecRegFetch::NotSpecial => None,
            SpecRegFetch::Owned {
                motion,
                width,
                lines,
            } => {
                spec_lines = lines;
                Some((motion, width))
            }
        }
    } else {
        None
    };

    let cur_line = cursor_pos().line;
    if !is_terminal() && !save(cur_line, cur_line + 1) {
        return;
    }

    let spec_api: Vec<ApiString> = spec_lines
        .iter_mut()
        .map(|line| ApiString {
            data: line.as_mut_ptr(),
            size: line.len().saturating_sub(1),
        })
        .collect();
    let (mut motion, width, entries): (i32, i32, &[ApiString]) =
        if let Some((motion, width)) = spec_meta {
            (motion, width, &spec_api)
        } else {
            read_yank_register_entries(name, reg)
        };

    let mut added = 0;
    let mut split = 0;
    'body: {
        if is_terminal() {
            terminal_paste(count, entries);
            break 'body;
        }
        if motion == 1 {
            if flags & 16 != 0 {
                if !save_cursor() {
                    break 'body;
                }
                let pos = cursor_pos();
                let (split_idx, tail_buf, head_buf) =
                    crate::cursor::with_buf_line(curbuf_ref(), pos.line, |cur_slice| {
                        let orig_col = (pos.col.max(0) as usize).min(cur_slice.len());
                        let mut split_idx = orig_col;
                        if direction == 1 && split_idx < cur_slice.len() {
                            split_idx = (split_idx + cluster_len(&cur_slice[split_idx..]))
                                .min(cur_slice.len());
                        }
                        (
                            split_idx,
                            build_charwise_tail_line(&[], &cur_slice[split_idx..]),
                            XmallocLineBuf::from_slice(&cur_slice[..split_idx]),
                        )
                    });
                split = split_idx as i32;
                append_one(pos.line, &tail_buf);
                replace(pos.line, head_buf);
                added += 1;
                direction = 1;
                update_changes(pos.line, 1, 1);
            }
            if flags & 32 != 0 {
                set_cursor_pos(curbuf_live().read(BUF_VISUAL_END));
                direction = 1;
            }
            let cur = cursor_pos();
            set_op_start(cur);
            set_op_end(cur);
        }
        if flags & 8 != 0 {
            motion = 1;
        }
        if entries.is_empty() {
            empty_register(name);
            break 'body;
        }
        if motion == 2 {
            let cur = cursor_pos();
            let bottom = (cur.line + entries.len() as i32 + 1).min(line_count() + 1);
            if !save(cur.line - 1, bottom) {
                break 'body;
            }
        } else if motion == 1 {
            let mut number = cursor_pos().line;
            if direction == -1 {
                crate::input::edit::motion::fold_window(
                    curwin_ref(),
                    number,
                    Some(&mut number),
                    None,
                    true,
                );
            } else {
                crate::input::edit::motion::fold_window(
                    curwin_ref(),
                    number,
                    None,
                    Some(&mut number),
                    true,
                );
            }
            if direction == 1 {
                number += 1;
            }
            let saved = if is_buffer_empty() {
                save(0, 2)
            } else {
                save(number - 1, number)
            };
            if !saved {
                break 'body;
            }
            let target_line = if direction == 1 { number - 1 } else { number };
            with_cursor_mut(|c| c.line = target_line);
            set_op_start(cursor_pos());
        } else if !save_cursor() {
            break 'body;
        }

        if ve == 4 && motion == 0 {
            if character() == 9 {
                let virtual_col = get_viscol();
                let should_advance = if direction == 1 {
                    tabstop_padding_at(virtual_col) != 1
                } else {
                    cursor_pos().extra > 0
                };
                if should_advance {
                    coladvance_force(virtual_col);
                } else {
                    with_cursor_mut(|c| c.extra = 0);
                }
            } else if cursor_pos().extra > 0 || character() == 0 {
                coladvance_force(get_viscol() + i32::from(direction == 1));
            }
        }

        if motion == 2 {
            added = put_blockwise(entries, width, direction, count, flags, ve, added);
        } else {
            let mut number = cursor_pos().line;
            let mut col = cursor_pos().col;
            let yank_length = entries[0].size as i32;
            if motion == 0 {
                if direction == 1 && character() != 0 {
                    let pos = cursor_pos();
                    let bytes =
                        crate::cursor::with_buf_line(curbuf_ref(), pos.line, |line_bytes| {
                            let c = (pos.col.max(0) as usize).min(line_bytes.len());
                            cluster_len(&line_bytes[c..]) as i32
                        });
                    col += bytes;
                    if yank_length != 0 {
                        with_cursor_mut(|c| c.col += bytes);
                        let mut e = op_end();
                        e.col += bytes;
                        set_op_end(e);
                    }
                }
                set_op_start(cursor_pos());
            } else if direction == -1 {
                number -= 1;
            }
            let new_cursor = cursor_pos();
            if motion == 0 && entries.len() == 1 {
                put_charwise_single(entries, number, col, count, flags);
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
        curwin_live_mut().write(win::SET_CURSWANT, 1);
        let cur_pos = cursor_pos();
        let len = line_len(cur_pos.line);
        if cur_pos.col > len {
            let (clamped_col, extra) = clamp_put_cursor_col(cur_pos.col, len, ve);
            with_cursor_mut(|c| {
                if ve == 4 {
                    c.extra = extra;
                }
                c.col = clamped_col;
            });
        }
    }

    if cmdmod_lockmarks() {
        set_op_start(original_start);
        set_op_end(original_end);
    }
    if !is_terminal() {
        reovim_base::editor_globals::set_visual_active(false);
    }
    adjust_eol();
}

/// # Safety
/// Native put arguments, register ownership and current state follow the original
/// register contract. Undo may reenter before source register storage is borrowed.
pub unsafe fn reovim_do_put(
    name: i32,
    reg: *mut YankRegister,
    direction: i32,
    count: i32,
    flags: i32,
) {
    do_put_inner(name, ptr::NonNull::new(reg), direction, count, flags);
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

        assert_eq!(
            build_charwise_tail_line(b"tail", b"rest").as_bytes(),
            b"tailrest"
        );
        assert_eq!(
            build_charwise_tail_line(b"ta\0il", b"rest").as_bytes(),
            b"ta"
        );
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

    #[test]
    fn special_register_lines_handles_expr_and_plain_registers() {
        let (motion, lines) = build_special_register_lines(61, b"foo\nbar\n");
        assert_eq!(motion, 1);
        assert_eq!(lines, vec![b"foo\0".to_vec(), b"bar\0".to_vec()]);

        let (motion, lines) = build_special_register_lines(61, b"single");
        assert_eq!(motion, 0);
        assert_eq!(lines, vec![b"single\0".to_vec()]);

        let (motion, lines) = build_special_register_lines(37, b"file.rs");
        assert_eq!(motion, 0);
        assert_eq!(lines, vec![b"file.rs\0".to_vec()]);
    }
}
