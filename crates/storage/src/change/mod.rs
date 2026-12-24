//! Text mutation and file-format state share Rust line storage and header controllers.
use crate::memline::{self, Lines};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::{
    Position,
    allocation::{self},
    garray::string_len,
    typed_refs::{
        BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveTabpage, LiveWindow,
        LiveWindowMut, WindowIter, buf, win,
    },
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

const BUF_LINES_STRUCT: FieldOffset<BufferTag, Lines> = FieldOffset::new(memline::LINES_OFFSET);

fn lines(b: LiveBuffer<'_>) -> *mut Lines {
    b.field_ptr(BUF_LINES_STRUCT)
}

fn visual() {
    // SAFETY: Main-thread current window and cursor are live across virtual-column expansion.
    unsafe {
        if retired::virtual_active(reovim_base::live_state::current_window_ptr())
            && (*cursor()).extra > 0
        {
            retired::coladvance_force(retired::getviscol());
        }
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

/// Computes `(effective_count, moved_bytes, reached_eol)` for deleting `count` bytes at `col`.
fn compute_delete_plan(old_len: i32, col: i32, count: i32) -> (i32, i32, bool) {
    let moved = old_len - col - count + 1;
    if moved <= 1 {
        (old_len - col, 1, true)
    } else {
        (count, moved, false)
    }
}

/// The byte offset of cursor column `col` in a line of `len` bytes: the end of the line when the
/// column lies past it. In Virtual Replace mode auto-format joins the last lines and then moves on
/// to a line that is gone (E315, E322), so the column was computed on text this line does not have.
pub(super) fn column_in(len: usize, col: i32) -> usize {
    (col.max(0) as usize).min(len)
}

/// Copies `old[..col]` and the retained tail `old[col + count..col + count + moved]` into `dst`.
fn splice_delete_bytes(old: &[u8], col: usize, count: usize, moved: usize, dst: &mut [u8]) {
    dst[..col].copy_from_slice(&old[..col]);
    dst[col..col + moved].copy_from_slice(&old[col + count..col + count + moved]);
}

/// Shifts `buf[col + count..col + count + moved]` left to `col` in place.
fn splice_delete_in_place(buf: &mut [u8], col: usize, count: usize, moved: usize) {
    buf.copy_within(col + count..col + count + moved, col);
}
/// Splices `text` into `old_with_nul` at byte offset `col` into `dst`, returning the NUL-terminated length.
fn splice_insert_bytes(old_with_nul: &[u8], col: usize, text: &[u8], dst: &mut [u8]) -> usize {
    dst[..col].copy_from_slice(&old_with_nul[..col]);
    dst[col..col + text.len()].copy_from_slice(text);
    let tail_with_nul = &old_with_nul[col..];
    dst[col + text.len()..col + text.len() + tail_with_nul.len()].copy_from_slice(tail_with_nul);
    spliced_len(col, text, tail_with_nul.len().saturating_sub(1))
}

/// Splices `text` (padded with spaces to `new_len`) replacing `old_len` bytes at `col` in `old_with_nul`,
/// returning the resulting NUL-terminated length.
fn splice_replace_bytes(
    old_with_nul: &[u8],
    col: usize,
    old_len: usize,
    text: &[u8],
    new_len: usize,
    dst: &mut [u8],
) -> usize {
    dst[..col].copy_from_slice(&old_with_nul[..col]);
    if old_with_nul.len() > col + old_len {
        let tail = &old_with_nul[col + old_len..];
        dst[col + new_len..col + new_len + tail.len()].copy_from_slice(tail);
    }
    dst[col..col + text.len()].copy_from_slice(text);
    dst[col + text.len()..col + new_len].fill(b' ');
    let tail = (new_len - text.len()) + old_with_nul.len().saturating_sub(col + old_len + 1);
    spliced_len(col, text, tail)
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

/// # Safety
/// Current buffer and extmark notification state survive the Native change callback.
pub unsafe extern "C-unwind" fn reovim_change_inserted(line: i32, col: i32, old: i32, new: i32) {
    // SAFETY: Main-thread current buffer and extmark state are live across the notification.
    unsafe {
        if reovim_base::editor_globals::curbuf_splice_pending() == 0 {
            retired::extmark_splice_cols(current(), line - 1, col, old, new, 1);
        }
        views::reovim_change_bytes(line, col);
    }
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

/// # Safety
/// Current buffer is live through mark/extmark and line notification callbacks.
pub unsafe extern "C-unwind" fn reovim_change_line_marks(line: i32, count: i32, delete: bool) {
    // SAFETY: Main-thread current buffer is live through mark/extmark adjustments and notifications.
    unsafe {
        if delete {
            let empty = count > 0 && (*lines(curbuf())).flags & 1 != 0;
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

/// # Safety
/// Input includes length readable bytes; insertion callbacks may throw but do not retain the stack state.
pub unsafe extern "C-unwind" fn reovim_change_insert_bytes(text: *mut u8, len: usize) {
    // SAFETY: Caller guarantees `text` is readable for `len` bytes across synchronous insertion calls.
    unsafe {
        let bytes = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(text, len)
        };
        let mut i = 0usize;
        while i < bytes.len() {
            let tail = &bytes[i..];
            let n = crate::grapheme::reovim_utfc_ptr2len_len(
                tail.as_ptr(),
                tail.len() as i32,
                retired::utf_composinglike,
            ) as usize;
            reovim_change_insert_character_bytes(tail.as_ptr().cast_mut(), n);
            i += n;
        }
    }
}

/// Length `string_len` reports for a freshly spliced line `head ++ text ++ tail`.
/// `head` and `tail` come from a cached memline line, which holds no NUL before its
/// terminator (NUL is stored as NL), so only the inserted `text` needs scanning.
/// This replaces a full-line `string_len` in the per-key insert paths.
fn spliced_len(head: usize, text: &[u8], tail: usize) -> usize {
    match text.iter().position(|&c| c == 0) {
        Some(k) => head + k,
        None => head + text.len() + tail,
    }
}

/// # Safety
/// Input is a terminated string valid across the ordered character insertion callbacks.
pub unsafe extern "C-unwind" fn reovim_change_insert_string_bytes(text: *mut u8) {
    // SAFETY: Caller guarantees `text` is NUL-terminated and live across insertion.
    unsafe {
        reovim_change_insert_bytes(text, string_len(text));
    }
}

/// # Safety
/// Character follows Native UTF encoding rules; insertion consumes the local encoded byte array synchronously.
pub unsafe extern "C-unwind" fn reovim_change_insert_character(character: i32) {
    let mut text = [0u8; 7];
    let len = crate::unicode::char2bytes_slice(character, &mut text);
    if text[0] == 0 {
        text[0] = b'\n';
    }
    // SAFETY: `text[..len]` is a valid local encoded character consumed synchronously.
    unsafe {
        reovim_change_insert_character_bytes(text.as_mut_ptr(), len);
    }
}

/// # Safety
/// Input span survives allocation/virtual-column expansion and the current buffer owns inserted text thereafter.
pub unsafe extern "C-unwind" fn reovim_change_insert_string(text: *mut u8, len: usize) {
    // SAFETY: Caller guarantees `text` is readable for `len` bytes and current buffer/cursor are live.
    unsafe {
        let line = (*cursor()).line;
        visual();
        let col = (*cursor()).col;
        let (old, old_len) = memline::ml_get_with_length(current(), line);
        let at = column_in(old_len as usize, col);
        let total = old_len as usize + len + 1;
        let new = allocation::reovim_xmalloc(total).cast::<u8>();
        let old_slice = core::slice::from_raw_parts(old, old_len as usize + 1);
        let inserted = if len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(text, len)
        };
        let dst = core::slice::from_raw_parts_mut(new, total);
        let new_len = splice_insert_bytes(old_slice, at, inserted, dst);
        debug_assert_eq!(new_len, string_len(new));
        memline::reovim_ml_replace_current_len(line, new, new_len, false);
        reovim_change_inserted(line, col, 0, len as i32);
        (*cursor()).col += len as i32;
    }
}

/// # Safety
/// Current cached line and byte count satisfy Native deletion bounds; callback reentry sees completed replacement.
pub unsafe extern "C-unwind" fn reovim_change_delete_bytes(
    mut count: i32,
    fix: bool,
    combine: bool,
) -> i32 {
    // SAFETY: Main-thread current buffer, cursor, and cached line satisfy Native deletion bounds.
    unsafe {
        let line = (*cursor()).line;
        let mut col = (*cursor()).col;
        let mut fix = fix;
        let old = memline::reovim_ml_get_impl(current(), line, false);
        let old_len = memline::reovim_ml_get_length(current(), line);
        if col >= old_len {
            return 0;
        }
        if count == 0 {
            return 1;
        }
        if count < 1 {
            let msg = format!("E292: Invalid count for del_bytes(): {}", i64::from(count));
            reovim_base::upcalls::siemsg(msg.as_bytes());
            return 0;
        }
        if reovim_base::live_state::delcombine()
            && combine
            && crate::grapheme::reovim_utfc_ptr2len(
                old.add(col as usize),
                retired::utf_composinglike,
            ) >= count
        {
            let first = old.add(col as usize);
            let mut state = 0;
            if retired::utf_composinglike(
                first,
                first.add(crate::utf8::reovim_utf_ptr2len(first) as usize),
                &mut state,
            ) {
                let mut n = col;
                loop {
                    col = n;
                    count = crate::utf8::reovim_utf_ptr2len(old.add(n as usize));
                    n += count;
                    if !retired::utf_composinglike(
                        old.add(col as usize),
                        old.add(n as usize),
                        &mut state,
                    ) {
                        break;
                    }
                }
                fix = false;
            }
        }
        let (eff_count, moved, reached_eol) = compute_delete_plan(old_len, col, count);
        if reached_eol
            && col > 0
            && fix
            && reovim_base::editor_globals::restart_edit() == 0
            && retired::get_ve_flags(reovim_base::live_state::current_window_ptr()) & VE_ONEMORE
                == 0
        {
            (*cursor()).col -= 1;
            (*cursor()).extra = 0;
            (*cursor()).col -= retired::utf_head_off(old, old.add((*cursor()).col as usize));
        }
        count = eff_count;
        let new_len = old_len - count;
        let allocate = memline::reovim_ml_allocated() == 0;
        let col_u = col as usize;
        let count_u = count as usize;
        let moved_u = moved as usize;
        if !allocate {
            memline::reovim_ml_current_deleted((*lines(curbuf())).text, old_len as isize);
            let buf = core::slice::from_raw_parts_mut(old, old_len as usize + 1);
            splice_delete_in_place(buf, col_u, count_u, moved_u);
            (*lines(curbuf())).text_length = new_len + 1;
        } else {
            let new = allocation::reovim_xmallocz(new_len as usize).cast::<u8>();
            let old_slice = core::slice::from_raw_parts(old, old_len as usize + 1);
            let dst = core::slice::from_raw_parts_mut(new, new_len as usize + 1);
            splice_delete_bytes(old_slice, col_u, count_u, moved_u, dst);
            memline::reovim_ml_replace_current(line, new, false);
        }
        reovim_change_inserted(line, col, count, 0);
        1
    }
}

/// # Safety
/// Current cursor points to a valid cluster or terminated end of line.
pub unsafe extern "C-unwind" fn reovim_change_delete_characters(count: i32, fix: i32) -> i32 {
    // SAFETY: Current cursor points into the NUL-terminated cached line.
    unsafe {
        let mut bytes = 0;
        let mut tail = CStr::from_ptr(
            memline::reovim_ml_position(&reovim_base::window_cursor::cursor()).cast(),
        )
        .to_bytes();
        let mut i = 0;
        while i < count && !tail.is_empty() {
            let len =
                crate::grapheme::reovim_utfc_ptr2len(tail.as_ptr(), retired::utf_composinglike);
            bytes += len;
            tail = &tail[len as usize..];
            i += 1;
        }
        reovim_change_delete_bytes(bytes, fix != 0, true)
    }
}

/// # Safety
/// Native multibyte adjustment and current cursor state are live.
pub unsafe extern "C-unwind" fn reovim_change_delete_character(fix: bool) -> i32 {
    // SAFETY: Main-thread current cursor and line buffer are live.
    unsafe {
        retired::mb_adjust_cursor();
        if *memline::reovim_ml_position(&reovim_base::window_cursor::cursor()) == 0 {
            0
        } else {
            reovim_change_delete_characters(1, i32::from(fix))
        }
    }
}

/// # Safety
/// Current cursor column is valid; replacement transfers the newly allocated line to memline ownership.
pub unsafe extern "C-unwind" fn reovim_change_truncate(fix: i32) {
    // SAFETY: Main-thread current cursor and buffer are live; `new` is owned by memline after replace.
    unsafe {
        let line = (*cursor()).line;
        let col = (*cursor()).col;
        let old = memline::reovim_ml_get_impl(current(), line, false);
        let new = if col == 0 {
            allocation::reovim_xstrdup(c"".as_ptr().cast())
        } else {
            allocation::reovim_xstrnsave(old, col as usize)
        };
        let deleted = memline::reovim_ml_get_length(current(), line) - col;
        memline::reovim_ml_replace_current(line, new, false);
        reovim_change_inserted(line, (*cursor()).col, deleted, 0);
        if fix != 0 && (*cursor()).col > 0 {
            (*cursor()).col -= 1;
        }
    }
}

/// # Safety
/// Undo/save and deletion callbacks retain Native buffer lifetime; cursor is corrected before marks notify Lua.
pub unsafe extern "C-unwind" fn reovim_change_delete_lines(count: i32, undo: bool) {
    // SAFETY: Main-thread current buffer and cursor remain live across undo/delete/mark callbacks.
    unsafe {
        let first = (*cursor()).line;
        if count <= 0 {
            return;
        }
        if undo && crate::undo::reovim_undo_save_range(first, count, 2) == 0 {
            return;
        }
        let n = memline::reovim_ml_delete_range(current(), first, count, 1);
        (*cursor()).col = 0;
        retired::check_cursor_lnum(reovim_base::live_state::current_window_ptr());
        reovim_change_line_marks(first, n, true);
    }
}

/// # Safety
/// Insert/replace text and current window/buffer stay live; ownership transfers to memline before notifications.
pub unsafe extern "C-unwind" fn reovim_change_insert_character_bytes(
    text: *mut u8,
    char_len: usize,
) {
    // SAFETY: Caller guarantees `text` is readable for `char_len` bytes and current window/buffer are live.
    unsafe {
        visual();
        let col = (*cursor()).col as usize;
        let line = (*cursor()).line;
        let (old, line_len) = memline::ml_get_with_length(current(), line);
        let line_len = line_len as usize + 1;
        let old_slice = core::slice::from_raw_parts(old, line_len);
        let text_len = line_len - 1;
        let at = column_in(text_len, (*cursor()).col);
        let mut old_len = 0usize;
        let mut new_len = char_len;
        if reovim_base::live_state::mode_state() & MODE_REPLACE_FLAG != 0 {
            if reovim_base::live_state::mode_state() & MODE_VREPLACE_FLAG != 0 {
                let mut curwin = curwin_mut();
                let old_list = curwin.read(win::LIST);
                if old_list != 0 && !reovim_base::option_values::CPOPTIONS.has_flag(b'L') {
                    curwin.write(win::LIST, 0);
                }
                let mut column = 0;
                retired::getvcol(
                    reovim_base::live_state::current_window_ptr(),
                    cursor(),
                    ptr::null_mut(),
                    &mut column,
                    ptr::null_mut(),
                );
                let target = column
                    + retired::win_chartabsize(
                        reovim_base::live_state::current_window_ptr(),
                        text,
                        column,
                    );
                while at + old_len < text_len && column < target {
                    let cur = &old_slice[at + old_len..];
                    column += retired::win_chartabsize(
                        reovim_base::live_state::current_window_ptr(),
                        cur.as_ptr().cast_mut(),
                        column,
                    );
                    if column > target && cur[0] == b'\t' {
                        break;
                    }
                    old_len += crate::grapheme::reovim_utfc_ptr2len(
                        cur.as_ptr(),
                        retired::utf_composinglike,
                    ) as usize;
                    if column > target {
                        new_len += (column - target) as usize;
                    }
                }
                curwin_mut().write(win::LIST, old_list);
            } else if at < text_len {
                old_len = crate::grapheme::reovim_utfc_ptr2len(
                    old_slice[at..].as_ptr(),
                    retired::utf_composinglike,
                ) as usize;
            }
            retired::replace_push_nul();
            retired::replace_push(old_slice[at..].as_ptr().cast_mut(), old_len);
        }
        let total = line_len + new_len - old_len;
        let new = allocation::reovim_xmalloc(total).cast::<u8>();
        let inserted = if char_len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(text, char_len)
        };
        let dst = core::slice::from_raw_parts_mut(new, total);
        let spliced = splice_replace_bytes(old_slice, at, old_len, inserted, new_len, dst);
        debug_assert_eq!(spliced, string_len(new));
        memline::reovim_ml_replace_current_len(line, new, spliced, false);
        reovim_change_inserted(line, col as i32, old_len as i32, new_len as i32);
        if reovim_base::live_state::showmatch()
            && reovim_base::live_state::mode_state() & MODE_INSERT != 0
            && reovim_base::editor_globals::msg_silent() == 0
            && !retired::ins_compl_active()
        {
            retired::showmatch(crate::utf8::reovim_utf_ptr2char(text));
        }
        if !reovim_base::live_state::revins()
            || reovim_base::live_state::mode_state() & MODE_REPLACE_FLAG != 0
        {
            (*cursor()).col += char_len as i32;
        }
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
    use super::{
        column_in, compute_delete_plan, format_differs_pure, splice_delete_bytes,
        splice_delete_in_place, splice_insert_bytes, splice_replace_bytes, spliced_len,
    };
    use core::ffi::CStr;

    /// Builds `head ++ text ++ tail ++ NUL` the way the insert paths do and checks that
    /// `spliced_len` equals the `string_len` it replaces. `string_len` is
    /// `CStr::from_ptr(..).count_bytes()`; the safe `from_bytes_until_nul` gives the same
    /// count on this owned, NUL-terminated buffer.
    fn check(head: &[u8], text: &[u8], tail: &[u8]) {
        let mut line = Vec::new();
        line.extend_from_slice(head);
        line.extend_from_slice(text);
        line.extend_from_slice(tail);
        line.push(0);
        let got = spliced_len(head.len(), text, tail.len());
        let want = CStr::from_bytes_until_nul(&line).unwrap().count_bytes();
        assert_eq!(got, want, "head={head:?} text={text:?} tail={tail:?}");
    }

    #[test]
    fn spliced_len_matches_string_len() {
        let long_1k = vec![b'a'; 1_000];
        let long_10k = "日本語x".repeat(2_500).into_bytes();
        let heads: [&[u8]; 4] = [b"", b"ab", &long_1k, &long_10k];
        let texts: [&[u8]; 8] = [
            b"",
            b"x",
            "é".as_bytes(),
            "😀".as_bytes(),
            b"\t",
            b"\0",
            b"ab\0cd",
            b"abc\0",
        ];
        let tails: [&[u8]; 4] = [b"", b"  ", b"tail", &long_1k];
        for head in heads {
            for text in texts {
                for tail in tails {
                    check(head, text, tail);
                }
            }
        }
    }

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
    fn delete_plan_and_slice_splicers() {
        assert_eq!(compute_delete_plan(10, 2, 3), (3, 6, false));
        assert_eq!(compute_delete_plan(10, 8, 5), (2, 1, true));

        let mut dst = vec![0u8; 9];
        let n = splice_insert_bytes(b"hello\0", 2, b"XYZ", &mut dst);
        assert_eq!(n, 8);
        assert_eq!(&dst, b"heXYZllo\0");

        let mut rep = vec![0u8; 8];
        let m = splice_replace_bytes(b"hello\0", 1, 2, b"Q", 4, &mut rep);
        assert_eq!(m, 7);
        assert_eq!(&rep, b"hQ   lo\0");

        let mut del_dst = vec![0u8; 4];
        splice_delete_bytes(b"hello\0", 1, 2, 3, &mut del_dst);
        assert_eq!(&del_dst, b"hlo\0");

        let mut inplace = b"hello\0".to_vec();
        splice_delete_in_place(&mut inplace, 1, 2, 3);
        assert_eq!(&inplace[..4], b"hlo\0");
    }
}
