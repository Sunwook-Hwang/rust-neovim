//! Text mutation and file-format state share Rust line storage and header controllers.
use crate::memline;
use core::{
    ffi::{CStr, c_void},
    ops::Range,
    ptr,
};
use reovim_base::{
    Position,
    allocation::{self},
    garray::string_len,
    typed_refs::{
        BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut,
        WindowIter, buf, win,
    },
    window_cursor,
};

pub(super) mod abi_types {
    pub use reovim_base::{Mark, MarkView};
}

// Editing mode flags.
const VE_ONEMORE: u32 = 8;
pub(super) const MODE_REPLACE_FLAG: i32 = 256;
pub(super) const MODE_VREPLACE_FLAG: i32 = 512;
pub(super) const MODE_INSERT: i32 = 16;

use reovim_base::live_state::current_buffer_ptr as current;

/// The current window; every caller runs after startup created one.
fn curwin<'a>() -> LiveWindow<'a> {
    reovim_base::live_state::current_window().expect("curwin must be live")
}

/// The current buffer; every caller runs after startup created one.
fn curbuf<'a>() -> LiveBuffer<'a> {
    reovim_base::live_state::current_buffer().expect("curbuf must be live")
}

fn curwin_mut<'a>() -> LiveWindowMut<'a> {
    reovim_base::live_state::current_window_mut().expect("curwin must be live")
}

fn curbuf_mut<'a>() -> LiveBufferMut<'a> {
    reovim_base::live_state::current_buffer_mut().expect("curbuf must be live")
}

fn cursor() -> *mut Position {
    curwin().field_ptr(win::CURSOR)
}

/// Puts spaces up to a cursor that is behind the end of the line, or inside a <Tab>.
fn visual() {
    if window_cursor::cursor().extra > 0
        // SAFETY: The current window is live.
        && unsafe { retired::virtual_active(reovim_base::live_state::current_window_ptr()) }
    {
        retired::coladvance_force(retired::getviscol());
    }
}

/// Pure format-comparison predicate for `reovim_change_format_differs`.
#[allow(clippy::too_many_arguments)]
fn format_differs_pure(
    start_ffc: i32,
    current_ffc: u8,
    binary: bool,
    fixeol: bool,
    start_eof: i32,
    eof: i32,
    start_eol: i32,
    eol: i32,
    start_bom: i32,
    bom: i32,
    start_encoding: Option<&[u8]>,
    encoding: &[u8],
) -> bool {
    if start_ffc != i32::from(current_ffc) {
        return true;
    }
    if (binary || !fixeol) && (start_eof != eof || start_eol != eol) {
        return true;
    }
    if !binary && start_bom != bom {
        return true;
    }
    match start_encoding {
        None => !encoding.is_empty(),
        Some(old) => old != encoding,
    }
}

/// How many of the `count` bytes to delete at `col` a line of `old_len` bytes has, and whether that
/// is all of its rest.
fn compute_delete_plan(old_len: i32, col: i32, count: i32) -> (i32, bool) {
    let rest = old_len - col;
    (count.min(rest), count >= rest)
}

/// The byte offset of cursor column `col` in a line of `len` bytes: the end of the line when the
/// column lies past it. In Virtual Replace mode auto-format joins the last lines and then moves on
/// to a line that is gone (E315, E322), so the column was computed on text this line does not have.
pub(super) fn column_in(len: usize, col: i32) -> usize {
    (col.max(0) as usize).min(len)
}

/// # Safety
/// Buffer and saved/current options are initialized; owned saved encoding is replaced only when different.
pub unsafe extern "C" fn reovim_change_save_format(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T` with valid format/encoding option pointers.
    unsafe {
        let raw_buf = BufferRef::from_raw_unchecked(b);
        let buf_ref = raw_buf.as_live();
        raw_buf.write(buf::START_FFC, i32::from(*buf_ref.read(buf::FORMAT)));
        raw_buf.write(buf::START_EOF, buf_ref.read(buf::EOF));
        raw_buf.write(buf::START_EOL, buf_ref.read(buf::EOL));
        raw_buf.write(buf::START_BOM, buf_ref.read(buf::BOM));
        let old = buf_ref.field_ptr(buf::START_ENCODING);
        let encoding = buf_ref.read(buf::FILEENCODING).cast_const();
        let encoding_bytes = buf_ref.read_cstr_bytes(buf::FILEENCODING);
        let needs_replace =
            (*old).is_null() || buf_ref.read_cstr_bytes(buf::START_ENCODING) != encoding_bytes;
        if needs_replace {
            allocation::reovim_xfree((*old).cast());
            *old = allocation::reovim_xstrdup(encoding);
        }
    }
}

/// # Safety
/// Never-loaded flags are checked before options; empty-buffer access may flush its cached line.
pub unsafe extern "C-unwind" fn reovim_change_format_differs(
    b: *mut c_void,
    ignore_empty: bool,
) -> bool {
    // SAFETY: Caller guarantees `b` is a live `buf_T` with valid format/encoding option pointers.
    unsafe {
        let buf_ref = BufferRef::from_raw_unchecked(b).as_live();
        let flags = buf_ref.read(buf::FLAGS);
        if flags & 4 != 0 {
            return false;
        }
        if ignore_empty
            && flags & 16 != 0
            && buf_ref.line_count() == 1
            && *memline::reovim_ml_get_impl(b, 1, false) == 0
        {
            return false;
        }
        let start_encoding = (!buf_ref.read(buf::START_ENCODING).is_null())
            .then(|| buf_ref.read_cstr_bytes(buf::START_ENCODING));
        let current_encoding = buf_ref.read_cstr_bytes(buf::FILEENCODING);
        format_differs_pure(
            buf_ref.read(buf::START_FFC),
            *buf_ref.read(buf::FORMAT),
            buf_ref.read(buf::BINARY) != 0,
            buf_ref.read(buf::FIXEOL) != 0,
            buf_ref.read(buf::START_EOF),
            buf_ref.read(buf::EOF),
            buf_ref.read(buf::START_EOL),
            buf_ref.read(buf::EOL),
            buf_ref.read(buf::START_BOM),
            buf_ref.read(buf::BOM),
            start_encoding,
            current_encoding,
        )
    }
}

/// # Safety
/// Buffer modification/UI scheduling fields are live; header flags retain Rust swap synchronization ordering.
pub unsafe extern "C-unwind" fn reovim_change_internal(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live `buf_T` on the main editor thread.
    unsafe {
        let buf_ref = BufferRef::from_raw_unchecked(b);
        buf_ref.write(buf::CHANGED, 1);
        buf_ref.write(buf::CHANGED_INVALID, true);
        retired::storage_set_flags(b);
        retired::redraw_buf_status_later(b);
        reovim_base::editor_globals::set_redraw_tabline(true);
        reovim_base::editor_globals::set_need_maketitle(1);
    }
}

/// # Safety
/// Buffer and format snapshots are live; changedtick callback runs after state/header/UI updates.
pub unsafe extern "C-unwind" fn reovim_change_unchanged(
    b: *mut c_void,
    format: bool,
    always: bool,
) {
    // SAFETY: Caller guarantees `b` is a live `buf_T` on the main editor thread.
    unsafe {
        let buf_ref = BufferRef::from_raw_unchecked(b);
        if buf_ref.read(buf::CHANGED) != 0 || (format && reovim_change_format_differs(b, false)) {
            buf_ref.write(buf::CHANGED, 0);
            buf_ref.write(buf::CHANGED_INVALID, true);
            retired::storage_set_flags(b);
            if format {
                reovim_change_save_format(b);
            }
            retired::redraw_buf_status_later(b);
            reovim_base::editor_globals::set_redraw_tabline(true);
            reovim_base::editor_globals::set_need_maketitle(1);
            retired::buffer_increment_tick(b);
        } else if always {
            retired::buffer_increment_tick(b);
        }
    }
}

/// Tells marks, extmarks, windows and listeners that `new` bytes took the place of `old` bytes at
/// column `col` of line `line` of the current buffer.
pub fn inserted_bytes(line: i32, col: i32, old: i32, new: i32) {
    if reovim_base::editor_globals::curbuf_splice_pending() == 0 {
        // SAFETY: The current buffer is live, and the splice takes nothing else but numbers.
        unsafe { retired::extmark_splice_cols(current(), line - 1, col, old, new, 1) };
    }
    views::changed_bytes(line, col);
}

/// # Safety
/// Buffer line ranges satisfy Native changed_lines arithmetic and ownership contracts.
pub unsafe extern "C-unwind" fn reovim_change_appended(b: *mut c_void, line: i32, count: i32) {
    // SAFETY: Caller guarantees `b` and `[line + 1, count]` obey Native changed_lines contracts.
    unsafe {
        views::reovim_change_lines(b, line + 1, 0, line + 1, count, true);
    }
}

/// # Safety
/// Buffer line ranges satisfy Native changed_lines arithmetic and ownership contracts.
pub unsafe extern "C-unwind" fn reovim_change_deleted(b: *mut c_void, line: i32, count: i32) {
    // SAFETY: Caller guarantees `b` and `[line, count]` obey Native changed_lines contracts.
    unsafe {
        views::reovim_change_lines(b, line, 0, line + count, -count, true);
    }
}

/// Current buffer is live through mark/extmark and line notification callbacks.
pub extern "C-unwind" fn reovim_change_line_marks(line: i32, count: i32, delete: bool) {
    // SAFETY: Main-thread current buffer is live through mark/extmark adjustments and notifications.
    unsafe {
        if delete {
            let empty = count > 0 && curbuf().has_no_lines();
            retired::mark_adjust(line, line + count - 1, i32::MAX, -count, 0);
            retired::extmark_adjust(
                current(),
                line,
                line + count - 1,
                i32::MAX,
                -count + i32::from(empty),
                1,
            );
            reovim_change_deleted(current(), line, count);
        } else {
            retired::mark_adjust(line + 1, i32::MAX, count, 0, 1);
            reovim_change_appended(current(), line, count);
        }
    }
}

/// Length in bytes of the character at the start of `text`, with its composing characters.
fn cluster_len(text: &[u8]) -> usize {
    reovim_base::grapheme::cluster_len_slice::<false>(
        text,
        reovim_base::live_state::arabic_shaping(),
        |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
    )
}

/// Whether the character at byte `next` of `line` composes with the one at byte `at`.
fn composes(line: &[u8], at: usize, next: usize, state: &mut i32) -> bool {
    line[next] >= 128
        && reovim_base::grapheme::composes_with(
            crate::utf8::decode_with_length_slice(&line[at..]).1,
            crate::utf8::decode_with_length_slice(&line[next..]).1,
            state,
            reovim_base::live_state::arabic_shaping(),
            |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
        )
}

/// Puts `with` and `padding` spaces in place of the bytes `range` of line `line`. The line ends at a
/// NUL in `with`, as every line does.
fn put_in_line(line: i32, range: Range<usize>, with: &[u8], padding: usize) {
    let mut buffer = curbuf_mut();
    if let Some(end) = with.iter().position(|&byte| byte == 0) {
        memline::splice_line(&mut buffer, line, range.start..usize::MAX, &with[..end]);
    } else if padding == 0 {
        memline::splice_line(&mut buffer, line, range, with);
    } else {
        let mut padded = with.to_vec();
        padded.resize(with.len() + padding, b' ');
        memline::splice_line(&mut buffer, line, range, &padded);
    }
}

/// Types `text` in front of the cursor, one character after the other: Replace mode overwrites with
/// them (`ins_bytes_len()`).
pub fn insert_bytes(text: &[u8]) {
    let mut rest = text;
    while !rest.is_empty() {
        let len = reovim_base::grapheme::cluster_len_slice::<true>(
            rest,
            reovim_base::live_state::arabic_shaping(),
            |a, b, state| reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state)),
        );
        let (character, behind) = rest.split_at(len.max(1));
        insert_char_bytes(character);
        rest = behind;
    }
}

/// Types the character `character` in front of the cursor (`ins_char()`).
pub fn insert_char(character: i32) {
    let mut text = [0u8; 7];
    let len = crate::unicode::char2bytes_slice(character, &mut text);
    if text[0] == 0 {
        text[0] = b'\n';
    }
    insert_char_bytes(&text[..len]);
}

/// Inserts `text` in front of the cursor in every mode and moves the cursor behind it
/// (`ins_str()`). Bound: that of [`memline::splice_line`].
pub fn insert_text(text: &[u8]) {
    let line = window_cursor::cursor().line;
    visual();
    let col = window_cursor::cursor().col;
    let len = memline::ml_get_line_bytes(&mut curbuf_mut(), line).len();
    let at = column_in(len, col);
    put_in_line(line, at..at, text, 0);
    inserted_bytes(line, col, 0, text.len() as i32);
    window_cursor::update_cursor(|pos| pos.col += text.len() as i32);
}

/// Deletes `count` bytes under and behind the cursor (`del_bytes()`). At the end of the line the
/// cursor moves back onto the last character when `fix` is set. With 'delcombine' and `combine`
/// only the last composing character goes away. False when the cursor is behind the line, or `count`
/// is negative. Bound: that of [`memline::replace_in_line`].
pub fn delete_bytes(mut count: i32, mut fix: bool, combine: bool) -> bool {
    let Position { line, mut col, .. } = window_cursor::cursor();
    let mut buffer = curbuf_mut();
    let old = memline::ml_get_line_with_nul(&mut buffer, line);
    let old_len = old.len() as i32 - 1;
    if col >= old_len {
        return false;
    }
    if count == 0 {
        return true;
    }
    if count < 1 {
        let msg = format!("E292: Invalid count for del_bytes(): {}", i64::from(count));
        reovim_base::upcalls::siemsg(msg.as_bytes());
        return false;
    }
    let char_len = |at: usize| crate::utf8::decode_with_length_slice(&old[at..]).0;
    let first = col as usize;
    if reovim_base::live_state::delcombine()
        && combine
        && cluster_len(&old[first..]) as i32 >= count
    {
        let mut state = 0;
        if composes(old, first, first + char_len(first), &mut state) {
            // The first pair is asked about a second time, with the state it left: as in nvim, that
            // decides which character of a flag or of a joined emoji goes away.
            let mut next = first;
            loop {
                let last = next;
                next += char_len(last);
                col = last as i32;
                count = (next - last) as i32;
                if !composes(old, last, next, &mut state) {
                    break;
                }
            }
            fix = false;
        }
    }
    let (count, reached_eol) = compute_delete_plan(old_len, col, count);
    if reached_eol
        && col > 0
        && fix
        && reovim_base::editor_globals::restart_edit() == 0
        && window_cursor::current().virtual_edit_flags() & VE_ONEMORE == 0
    {
        window_cursor::update_cursor(|pos| {
            pos.col -= 1;
            pos.extra = 0;
            pos.col -= memline::head_offset(old, pos.col as usize);
        });
    }
    let range = col as usize..(col + count) as usize;
    if memline::count_edited_line(&mut buffer) {
        memline::replace_in_line(&mut buffer, line, range, b"");
    } else {
        memline::splice_line(&mut buffer, line, range, b"");
    }
    inserted_bytes(line, col, count, 0);
    true
}

/// Deletes `count` characters under and behind the cursor (`del_chars()`), as [`delete_bytes`].
pub fn delete_characters(count: i32, fix: bool) -> bool {
    let Position { line, col, .. } = window_cursor::cursor();
    let mut buffer = curbuf_mut();
    let text = memline::ml_get_line_bytes(&mut buffer, line);
    let mut rest = text.get(col as usize..).unwrap_or_default();
    let mut bytes = 0;
    for _ in 0..count {
        if rest.is_empty() {
            break;
        }
        let len = cluster_len(rest);
        bytes += len;
        rest = &rest[len..];
    }
    delete_bytes(bytes as i32, fix, true)
}

/// Deletes the character under the cursor (`del_char()`). False at the end of the line.
pub fn delete_character(fix: bool) -> bool {
    // SAFETY: The current window, its buffer and the cursor are live.
    unsafe { retired::mb_adjust_cursor() };
    let Position { line, col, .. } = window_cursor::cursor();
    // A NUL in the line ends the text: bytes that a conversion dropped are behind it.
    let under_cursor = memline::ml_get_line_bytes(&mut curbuf_mut(), line)
        .get(col as usize)
        .copied();
    under_cursor.is_some_and(|byte| byte != 0) && delete_characters(1, fix)
}

/// Deletes the text under and behind the cursor (`truncate_line()`); `fix` moves the cursor back
/// onto the text.
pub fn truncate_line(fix: bool) {
    let Position { line, col, .. } = window_cursor::cursor();
    let mut buffer = curbuf_mut();
    let text = memline::ml_get_line_bytes(&mut buffer, line);
    let deleted = text.len() as i32 - col;
    // What is kept ends at its first NUL.
    let kept = memchr::memchr(0, &text[..text.len().min(col as usize)]);
    let end = kept.unwrap_or(col as usize);
    memline::splice_line(&mut buffer, line, end..usize::MAX, b"");
    inserted_bytes(line, col, deleted, 0);
    if fix {
        window_cursor::update_cursor(|pos| {
            if pos.col > 0 {
                pos.col -= 1;
            }
        });
    }
}

/// Deletes `count` lines from the cursor line on (`del_lines()`), and saves them for undo first when
/// `undo` is set.
pub fn delete_lines(count: i32, undo: bool) {
    let first = window_cursor::cursor().line;
    if count <= 0 {
        return;
    }
    // SAFETY: The current buffer and window are live, and the lines are looked up by number again
    // after each step.
    unsafe {
        if undo && crate::undo::reovim_undo_save_range(first, count, 2) == 0 {
            return;
        }
        let n = memline::reovim_ml_delete_range(current(), first, count, 1);
        window_cursor::set_cursor_col(0);
        retired::check_cursor_lnum(reovim_base::live_state::current_window_ptr());
        reovim_change_line_marks(first, n, true);
    }
}

/// Screen cells of the character at the start of `text`, which ends with a NUL, at column `column`.
fn cells_at(text: &[u8], column: i32) -> i32 {
    assert_eq!(text.last(), Some(&0));
    // SAFETY: `text` is a C string that is only read, and the current window is live.
    unsafe {
        retired::win_chartabsize(
            reovim_base::live_state::current_window_ptr(),
            text.as_ptr().cast_mut(),
            column,
        )
    }
}

/// What `text`, typed in Virtual Replace mode, replaces from byte `at` of the cursor line on: the
/// number of bytes, and of the spaces that fill the rest of their screen cells.
fn virtually_replaced(at: usize, text: &[u8]) -> (usize, usize) {
    let mut window = curwin_mut();
    let old_list = window.read(win::LIST);
    if old_list != 0 && !reovim_base::option_values::CPOPTIONS.has_flag(b'L') {
        window.write(win::LIST, 0);
    }
    let mut column = 0;
    let mut pos = window_cursor::cursor();
    // SAFETY: The current window is live; the position and the column are locals.
    unsafe {
        retired::getvcol(
            reovim_base::live_state::current_window_ptr(),
            &mut pos,
            ptr::null_mut(),
            &mut column,
            ptr::null_mut(),
        );
    }
    let target = column + cells_at(&[text, b"\0"].concat(), column);
    let (mut bytes, mut padding) = (0, 0);
    let mut buffer = curbuf_mut();
    let tail = &memline::ml_line_again(&mut buffer, pos.line)[at..];
    while bytes + 1 < tail.len() && column < target {
        let rest = &tail[bytes..];
        column += cells_at(rest, column);
        // A <Tab> that reaches further than the new character stays.
        if column > target && rest[0] == b'\t' {
            break;
        }
        bytes += cluster_len(rest);
        if column > target {
            padding += (column - target) as usize;
        }
    }
    curwin_mut().write(win::LIST, old_list);
    (bytes, padding)
}

/// Keeps the bytes that a character replaces on the replace stack, for <BS>.
fn save_replaced(bytes: &[u8]) {
    retired::replace_push_nul();
    // SAFETY: The stack copies the bytes.
    unsafe { retired::replace_push(bytes.as_ptr().cast_mut(), bytes.len()) };
}

/// Types `text`, one character with its composing characters, in front of the cursor: Replace mode
/// overwrites what is there and keeps that for <BS> (`ins_char_bytes()`). Bound: that of
/// [`memline::splice_line`].
pub fn insert_char_bytes(text: &[u8]) {
    visual();
    let mode = reovim_base::live_state::mode_state();
    let Position { line, col, .. } = window_cursor::cursor();
    let mut buffer = curbuf_mut();
    let len = memline::ml_get_line_bytes(&mut buffer, line).len();
    let at = column_in(len, col);
    let (mut replaced, mut padding) = (0, 0);
    if mode & MODE_REPLACE_FLAG != 0 {
        if mode & MODE_VREPLACE_FLAG != 0 {
            (replaced, padding) = virtually_replaced(at, text);
        }
        let old = &memline::ml_line_again(&mut buffer, line)[at..];
        if mode & MODE_VREPLACE_FLAG == 0 {
            replaced = cluster_len(old);
        }
        save_replaced(&old[..replaced]);
    }
    put_in_line(line, at..at + replaced, text, padding);
    inserted_bytes(line, col, replaced as i32, (text.len() + padding) as i32);
    if reovim_base::live_state::showmatch()
        && reovim_base::live_state::mode_state() & MODE_INSERT != 0
        && reovim_base::editor_globals::msg_silent() == 0
        && !retired::ins_compl_active()
    {
        let (_, character) = crate::utf8::decode_with_length_slice(text);
        // SAFETY: Showing the match takes a character and works on the current window, which is live.
        unsafe { retired::showmatch(character) };
    }
    if !reovim_base::live_state::revins()
        || reovim_base::live_state::mode_state() & MODE_REPLACE_FLAG != 0
    {
        window_cursor::update_cursor(|pos| pos.col += text.len() as i32);
    }
}

pub mod leader;

pub mod views;

pub mod notify;

pub mod common;

pub mod open;

mod retired;

pub use reovim_change_appended as appended_lines_buf;

pub use reovim_change_deleted as deleted_lines_buf;

#[cfg(test)]
mod tests {
    use super::{cluster_len, column_in, composes, compute_delete_plan, format_differs_pure};

    #[test]
    fn column_in_stays_inside_the_line() {
        assert_eq!(column_in(4, 2), 2);
        assert_eq!(column_in(4, 4), 4);
        assert_eq!(column_in(3, 5), 3);
        assert_eq!(column_in(0, 1), 0);
    }

    #[test]
    fn format_differs_checks_ffc_eol_bom_and_encoding() {
        assert!(!format_differs_pure(
            b'u' as i32,
            b'u',
            false,
            true,
            0,
            1,
            0,
            1,
            0,
            0,
            Some(b"utf-8"),
            b"utf-8",
        ));
        assert!(format_differs_pure(
            b'u' as i32,
            b'd',
            false,
            true,
            0,
            0,
            0,
            0,
            0,
            0,
            Some(b"utf-8"),
            b"utf-8",
        ));
        assert!(format_differs_pure(
            b'u' as i32,
            b'u',
            false,
            true,
            0,
            0,
            0,
            0,
            0,
            1,
            None,
            b"",
        ));
        assert!(format_differs_pure(
            b'u' as i32,
            b'u',
            false,
            true,
            0,
            0,
            0,
            0,
            0,
            0,
            None,
            b"latin1",
        ));
    }

    #[test]
    fn a_delete_stops_at_the_end_of_the_line() {
        assert_eq!(compute_delete_plan(10, 2, 3), (3, false));
        assert_eq!(compute_delete_plan(10, 7, 2), (2, false));
        assert_eq!(compute_delete_plan(10, 7, 3), (3, true));
        assert_eq!(compute_delete_plan(10, 8, 5), (2, true));
        assert_eq!(compute_delete_plan(10, 0, i32::MAX), (10, true));
    }

    #[test]
    fn composing_characters_belong_to_the_one_in_front() {
        let line = "e\u{0301}\u{0302}x\0".as_bytes();
        assert_eq!(cluster_len(line), 5);
        assert_eq!(cluster_len(&line[5..]), 1);
        assert_eq!(cluster_len(b"\0"), 0);
        let mut state = 0;
        assert!(composes(line, 0, 1, &mut state));
        assert!(composes(line, 1, 3, &mut state));
        assert!(!composes(line, 3, 5, &mut state));
    }
}
