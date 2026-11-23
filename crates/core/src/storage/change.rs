//! Text mutation and file-format state share Rust line storage and header controllers.
use super::{
    buffer::{self, Host as BufferHost},
    memline::{
        self, Host as MemlineHost, Lines,
        lifecycle::{self, LifecycleHost},
    },
};
use crate::{
    allocation::{self, AllocationHost},
    garray::string_len,
    value::{
        mbyte::{self, MbyteHost, Position},
        window::WindowHost,
    },
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct ChangeHost {
    pub views: *const views::ViewHost,
    pub options: *const crate::options::OptionHost,
    pub comments: usize,
    pub memline: *const MemlineHost,
    pub lifecycle: *const LifecycleHost,
    pub buffer: *const BufferHost,
    pub window: *const WindowHost,
    pub mbyte: *const MbyteHost,
    pub allocation: *const AllocationHost,
    pub invalid: usize,
    pub format: usize,
    pub eof: usize,
    pub bomb: usize,
    pub start_format: usize,
    pub start_eof: usize,
    pub start_eol: usize,
    pub start_bomb: usize,
    pub start_encoding: usize,
    pub redraw_tab: *mut bool,
    pub title: *mut bool,
    pub splice_pending: *const i32,
    pub delcombine: *const i32,
    pub restart: *const i32,
    pub onemore: u32,
    pub status: unsafe extern "C" fn(*mut c_void),
    pub splice_cols: unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, i32),
    pub mark_adjust: unsafe extern "C-unwind" fn(i32, i32, i32, i32, i32),
    pub extmark_adjust: unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, i32),
    pub compose: unsafe extern "C" fn(*const u8, *const u8, *mut i32) -> bool,
    pub force_column: unsafe extern "C" fn(i32) -> i32,
    pub visual_column: unsafe extern "C" fn() -> i32,
    pub adjust_cursor: unsafe extern "C" fn(),
    pub virtual_flags: unsafe extern "C" fn(*mut c_void) -> u32,
    pub cursor_line: unsafe extern "C" fn(*mut c_void),
    pub undo: *const super::undo::UndoHost,
    pub invalid_count: unsafe extern "C-unwind" fn(i32),
    pub state: *const i32,
    pub list: usize,
    pub replace_flag: i32,
    pub virtual_replace_flag: i32,
    pub insert_flag: i32,
    pub showmatch: *const i32,
    pub rightleft: *const i32,
    pub silent: *const i32,
    pub cpo: *const *const u8,
    pub virtual_column:
        unsafe extern "C" fn(*mut c_void, *mut Position, *mut i32, *mut i32, *mut i32),
    pub character_cells: unsafe extern "C" fn(*mut c_void, *mut u8, i32) -> i32,
    pub push_null: unsafe extern "C" fn(),
    pub push_replaced: unsafe extern "C" fn(*mut u8, usize),
    pub completion_active: unsafe extern "C" fn() -> bool,
    pub match_character: unsafe extern "C-unwind" fn(i32),
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
unsafe fn current(h: &ChangeHost) -> *mut c_void {
    unsafe { *(*h.memline).current }
}
unsafe fn cursor(h: &ChangeHost) -> *mut Position {
    unsafe {
        let w = &*h.window;
        field(*w.current_win, w.win_cursor)
    }
}
unsafe fn lines(b: *mut c_void, h: &ChangeHost) -> *mut Lines {
    unsafe { field(b, (*h.memline).lines_offset) }
}
unsafe fn differing(a: *const u8, b: *const u8) -> bool {
    unsafe { CStr::from_ptr(a.cast()) != CStr::from_ptr(b.cast()) }
}
unsafe fn visual(h: &ChangeHost) {
    unsafe {
        if ((*h.window).virtual_active)(*(*h.window).current_win) && (*cursor(h)).extra > 0 {
            (h.force_column)((h.visual_column)());
        }
    }
}
/// # Safety
/// Buffer and saved/current options are initialized; owned saved encoding is replaced only when different.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_change_save_format(b: *mut c_void, host: *const ChangeHost) {
    unsafe {
        let h = &*host;
        *field::<i32>(b, h.start_format) = i32::from(**field::<*const u8>(b, h.format));
        *field::<i32>(b, h.start_eof) = *field::<i32>(b, h.eof);
        *field::<i32>(b, h.start_eol) = *field::<i32>(b, (*h.memline).eol);
        *field::<i32>(b, h.start_bomb) = *field::<i32>(b, h.bomb);
        let old = field::<*mut u8>(b, h.start_encoding);
        let encoding = *field::<*const u8>(b, (*h.lifecycle).encoding);
        if (*old).is_null() || differing(*old, encoding) {
            allocation::reovim_xfree((*old).cast(), h.allocation);
            *old = allocation::reovim_xstrdup(encoding, h.allocation);
        }
    }
}
/// # Safety
/// Never-loaded flags are checked before options; empty-buffer access may flush its cached line.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_format_differs(
    b: *mut c_void,
    ignore_empty: bool,
    host: *const ChangeHost,
) -> bool {
    unsafe {
        let h = &*host;
        let flags = *field::<i32>(b, (*h.lifecycle).flags);
        if flags & 4 != 0 {
            return false;
        }
        if ignore_empty
            && flags & 16 != 0
            && (*lines(b, h)).count == 1
            && *memline::reovim_ml_get_impl(b, 1, false, h.memline) == 0
        {
            return false;
        }
        if *field::<i32>(b, h.start_format) != i32::from(**field::<*const u8>(b, h.format)) {
            return true;
        }
        let binary = *field::<i32>(b, (*h.memline).binary) != 0;
        if (binary || *field::<i32>(b, (*h.memline).fixeol) == 0)
            && (*field::<i32>(b, h.start_eof) != *field::<i32>(b, h.eof)
                || *field::<i32>(b, h.start_eol) != *field::<i32>(b, (*h.memline).eol))
        {
            return true;
        }
        if !binary && *field::<i32>(b, h.start_bomb) != *field::<i32>(b, h.bomb) {
            return true;
        }
        let old = *field::<*const u8>(b, h.start_encoding);
        let encoding = *field::<*const u8>(b, (*h.lifecycle).encoding);
        if old.is_null() {
            *encoding != 0
        } else {
            differing(old, encoding)
        }
    }
}
/// # Safety
/// Buffer modification/UI scheduling fields are live; header flags retain Rust swap synchronization ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_internal(b: *mut c_void, host: *const ChangeHost) {
    unsafe {
        let h = &*host;
        *field::<i32>(b, (*h.lifecycle).changed) = 1;
        *field::<bool>(b, h.invalid) = true;
        lifecycle::reovim_storage_set_flags(b, h.lifecycle);
        (h.status)(b);
        *h.redraw_tab = true;
        *h.title = true;
    }
}
/// # Safety
/// Buffer and format snapshots are live; changedtick callback runs after state/header/UI updates.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_unchanged(
    b: *mut c_void,
    format: bool,
    always: bool,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        if *field::<i32>(b, (*h.lifecycle).changed) != 0
            || (format && reovim_change_format_differs(b, false, h))
        {
            *field::<i32>(b, (*h.lifecycle).changed) = 0;
            *field::<bool>(b, h.invalid) = true;
            lifecycle::reovim_storage_set_flags(b, h.lifecycle);
            if format {
                reovim_change_save_format(b, h);
            }
            (h.status)(b);
            *h.redraw_tab = true;
            *h.title = true;
            buffer::reovim_buffer_increment_tick(b, h.buffer);
        } else if always {
            buffer::reovim_buffer_increment_tick(b, h.buffer);
        }
    }
}
/// # Safety
/// Current buffer and extmark notification state survive the Native change callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_inserted(
    line: i32,
    col: i32,
    old: i32,
    new: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        if *h.splice_pending == 0 {
            (h.splice_cols)(current(h), line - 1, col, old, new, 1);
        }
        views::reovim_change_bytes(line, col, h.views);
    }
}
/// # Safety
/// Buffer line ranges satisfy Native changed_lines arithmetic and ownership contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_appended(
    b: *mut c_void,
    line: i32,
    count: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        views::reovim_change_lines(b, line + 1, 0, line + 1, count, true, h.views);
    }
}
/// # Safety
/// Buffer line ranges satisfy Native changed_lines arithmetic and ownership contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_deleted(
    b: *mut c_void,
    line: i32,
    count: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        views::reovim_change_lines(b, line, 0, line + count, -count, true, h.views);
    }
}
/// # Safety
/// Current buffer is live through mark/extmark and line notification callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_line_marks(
    line: i32,
    count: i32,
    delete: bool,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        if delete {
            let empty = count > 0 && (*lines(current(h), h)).flags & 1 != 0;
            (h.mark_adjust)(line, line + count - 1, i32::MAX, -count, 0);
            (h.extmark_adjust)(
                current(h),
                line,
                line + count - 1,
                i32::MAX,
                -count + i32::from(empty),
                1,
            );
            reovim_change_deleted(current(h), line, count, h);
        } else {
            (h.mark_adjust)(line + 1, i32::MAX, count, 0, 1);
            reovim_change_appended(current(h), line, count, h);
        }
    }
}
/// # Safety
/// Input includes length readable bytes; insertion callbacks may throw but do not retain the stack state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_insert_bytes(
    text: *mut u8,
    len: usize,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let mut i = 0;
        while i < len {
            let n =
                crate::grapheme::reovim_utfc_ptr2len_len(text.add(i), (len - i) as i32, h.compose)
                    as usize;
            reovim_change_insert_character_bytes(text.add(i), n, h);
            i += n;
        }
    }
}
/// # Safety
/// Input is a terminated string valid across the ordered character insertion callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_insert_string_bytes(
    text: *mut u8,
    host: *const ChangeHost,
) {
    unsafe {
        reovim_change_insert_bytes(text, string_len(text), host);
    }
}
/// # Safety
/// Character follows Native UTF encoding rules; insertion consumes the local encoded byte array synchronously.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_insert_character(
    character: i32,
    host: *const ChangeHost,
) {
    unsafe {
        let mut text = [0u8; 7];
        let len = crate::unicode::reovim_utf_char2bytes(character, text.as_mut_ptr()) as usize;
        if text[0] == 0 {
            text[0] = b'\n';
        }
        reovim_change_insert_character_bytes(text.as_mut_ptr(), len, host);
    }
}
/// # Safety
/// Input span survives allocation/virtual-column expansion and the current buffer owns inserted text thereafter.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_insert_string(
    text: *mut u8,
    len: usize,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let line = (*cursor(h)).line;
        visual(h);
        let col = (*cursor(h)).col;
        let old = memline::reovim_ml_get_impl(current(h), line, false, h.memline);
        let old_len = memline::reovim_ml_get_length(current(h), line, h.memline);
        let new = allocation::reovim_xmalloc(old_len as usize + len + 1, h.allocation).cast::<u8>();
        if col > 0 {
            ptr::copy_nonoverlapping(old, new, col as usize);
        }
        ptr::copy(text, new.add(col as usize), len);
        let bytes = old_len - col + 1;
        assert!(bytes >= 0);
        ptr::copy(
            old.add(col as usize),
            new.add(col as usize + len),
            bytes as usize,
        );
        memline::reovim_ml_replace_current(line, new, false, h.memline);
        reovim_change_inserted(line, col, 0, len as i32, h);
        (*cursor(h)).col += len as i32;
    }
}
/// # Safety
/// Current cached line and byte count satisfy Native deletion bounds; callback reentry sees completed replacement.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_delete_bytes(
    mut count: i32,
    fix: bool,
    combine: bool,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let line = (*cursor(h)).line;
        let mut col = (*cursor(h)).col;
        let mut fix = fix;
        let old = memline::reovim_ml_get_impl(current(h), line, false, h.memline);
        let old_len = memline::reovim_ml_get_length(current(h), line, h.memline);
        if col >= old_len {
            return 0;
        }
        if count == 0 {
            return 1;
        }
        if count < 1 {
            (h.invalid_count)(count);
            return 0;
        }
        if *h.delcombine != 0
            && combine
            && crate::grapheme::reovim_utfc_ptr2len(old.add(col as usize), h.compose) >= count
        {
            let first = old.add(col as usize);
            let mut state = 0;
            if (h.compose)(
                first,
                first.add(crate::utf8::reovim_utf_ptr2len(first) as usize),
                &mut state,
            ) {
                let mut n = col;
                loop {
                    col = n;
                    count = crate::utf8::reovim_utf_ptr2len(old.add(n as usize));
                    n += count;
                    if !(h.compose)(old.add(col as usize), old.add(n as usize), &mut state) {
                        break;
                    }
                }
                fix = false;
            }
        }
        let mut moved = old_len - col - count + 1;
        if moved <= 1 {
            if col > 0
                && fix
                && *h.restart == 0
                && (h.virtual_flags)(*(*h.window).current_win) & h.onemore == 0
            {
                (*cursor(h)).col -= 1;
                (*cursor(h)).extra = 0;
                (*cursor(h)).col -=
                    mbyte::reovim_utf_head_off(old, old.add((*cursor(h)).col as usize), h.mbyte);
            }
            count = old_len - col;
            moved = 1;
        }
        let new_len = old_len - count;
        let allocate = memline::reovim_ml_allocated(h.memline) == 0;
        let new;
        if !allocate {
            memline::reovim_ml_current_deleted(
                (*lines(current(h), h)).text,
                old_len as isize,
                h.memline,
            );
            new = old;
        } else {
            new = allocation::reovim_xmallocz(new_len as usize, h.allocation).cast::<u8>();
            ptr::copy_nonoverlapping(old, new, col as usize);
        }
        ptr::copy(
            old.add((col + count) as usize),
            new.add(col as usize),
            moved as usize,
        );
        if allocate {
            memline::reovim_ml_replace_current(line, new, false, h.memline);
        } else {
            (*lines(current(h), h)).text_length = new_len + 1;
        }
        reovim_change_inserted(line, col, count, 0, h);
        1
    }
}
/// # Safety
/// Current cursor points to a valid cluster or terminated end of line.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_delete_characters(
    count: i32,
    fix: i32,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut bytes = 0;
        let mut text = memline::reovim_ml_position(cursor(h), h.memline);
        let mut i = 0;
        while i < count && *text != 0 {
            let len = crate::grapheme::reovim_utfc_ptr2len(text, h.compose);
            bytes += len;
            text = text.add(len as usize);
            i += 1;
        }
        reovim_change_delete_bytes(bytes, fix != 0, true, h)
    }
}
/// # Safety
/// Native multibyte adjustment and current cursor state are live.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_delete_character(
    fix: bool,
    host: *const ChangeHost,
) -> i32 {
    unsafe {
        let h = &*host;
        (h.adjust_cursor)();
        if *memline::reovim_ml_position(cursor(h), h.memline) == 0 {
            0
        } else {
            reovim_change_delete_characters(1, i32::from(fix), h)
        }
    }
}
/// # Safety
/// Current cursor column is valid; replacement transfers the newly allocated line to memline ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_truncate(fix: i32, host: *const ChangeHost) {
    unsafe {
        let h = &*host;
        let line = (*cursor(h)).line;
        let col = (*cursor(h)).col;
        let old = memline::reovim_ml_get_impl(current(h), line, false, h.memline);
        let new = if col == 0 {
            allocation::reovim_xstrdup(c"".as_ptr().cast(), h.allocation)
        } else {
            allocation::reovim_xstrnsave(old, col as usize, h.allocation)
        };
        let deleted = memline::reovim_ml_get_length(current(h), line, h.memline) - col;
        memline::reovim_ml_replace_current(line, new, false, h.memline);
        reovim_change_inserted(line, (*cursor(h)).col, deleted, 0, h);
        if fix != 0 && (*cursor(h)).col > 0 {
            (*cursor(h)).col -= 1;
        }
    }
}
/// # Safety
/// Undo/save and deletion callbacks retain Native buffer lifetime; cursor is corrected before marks notify Lua.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_delete_lines(
    count: i32,
    undo: bool,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let first = (*cursor(h)).line;
        if count <= 0 {
            return;
        }
        if undo && super::undo::reovim_undo_save_range(first, count, 2, h.undo) == 0 {
            return;
        }
        let mut n = 0;
        while n < count {
            if (*lines(current(h), h)).flags & 1 != 0 {
                break;
            }
            memline::reovim_ml_delete_current(first, 1, h.memline);
            n += 1;
            if first > (*lines(current(h), h)).count {
                break;
            }
        }
        (*cursor(h)).col = 0;
        (h.cursor_line)(*(*h.window).current_win);
        reovim_change_line_marks(first, n, true, h);
    }
}

/// # Safety
/// Insert/replace text and current window/buffer stay live; ownership transfers to memline before notifications.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_insert_character_bytes(
    text: *mut u8,
    char_len: usize,
    host: *const ChangeHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.window;
        visual(h);
        let col = (*cursor(h)).col as usize;
        let line = (*cursor(h)).line;
        let old = memline::reovim_ml_get_impl(current(h), line, false, h.memline);
        let line_len = memline::reovim_ml_get_length(current(h), line, h.memline) as usize + 1;
        let mut old_len = 0usize;
        let mut new_len = char_len;
        if *h.state & h.replace_flag != 0 {
            if *h.state & h.virtual_replace_flag != 0 {
                let old_list = *field::<i32>(*w.current_win, h.list);
                if old_list != 0 && !CStr::from_ptr((*h.cpo).cast()).to_bytes().contains(&b'L') {
                    *field::<i32>(*w.current_win, h.list) = 0;
                }
                let mut column = 0;
                (h.virtual_column)(
                    *w.current_win,
                    cursor(h),
                    ptr::null_mut(),
                    &mut column,
                    ptr::null_mut(),
                );
                let target = column + (h.character_cells)(*w.current_win, text, column);
                while *old.add(col + old_len) != 0 && column < target {
                    column += (h.character_cells)(*w.current_win, old.add(col + old_len), column);
                    if column > target && *old.add(col + old_len) == b'\t' {
                        break;
                    }
                    old_len +=
                        crate::grapheme::reovim_utfc_ptr2len(old.add(col + old_len), h.compose)
                            as usize;
                    if column > target {
                        new_len += (column - target) as usize;
                    }
                }
                *field::<i32>(*w.current_win, h.list) = old_list;
            } else if *old.add(col) != 0 {
                old_len = crate::grapheme::reovim_utfc_ptr2len(old.add(col), h.compose) as usize;
            }
            (h.push_null)();
            (h.push_replaced)(old.add(col), old_len);
        }
        let new =
            allocation::reovim_xmalloc(line_len + new_len - old_len, h.allocation).cast::<u8>();
        if col > 0 {
            ptr::copy_nonoverlapping(old, new, col);
        }
        let p = new.add(col);
        if line_len > col + old_len {
            ptr::copy(
                old.add(col + old_len),
                p.add(new_len),
                line_len - col - old_len,
            );
        }
        ptr::copy(text, p, char_len);
        for i in char_len..new_len {
            *p.add(i) = b' ';
        }
        memline::reovim_ml_replace_current(line, new, false, h.memline);
        reovim_change_inserted(line, col as i32, old_len as i32, new_len as i32, h);
        if *h.showmatch != 0
            && *h.state & h.insert_flag != 0
            && *h.silent == 0
            && !(h.completion_active)()
        {
            (h.match_character)(crate::utf8::reovim_utf_ptr2char(text));
        }
        if *h.rightleft == 0 || *h.state & h.replace_flag != 0 {
            (*cursor(h)).col += char_len as i32;
        }
    }
}

pub mod leader;

pub mod views;

pub mod notify;

pub mod common;

pub mod open;

pub(crate) unsafe fn appended_lines_buf(b: *mut c_void, line: i32, count: i32) {
    unsafe { reovim_change_appended(b, line, count, crate::host_tables::storage_change()) }
}

pub(crate) unsafe fn deleted_lines_buf(b: *mut c_void, line: i32, count: i32) {
    unsafe { reovim_change_deleted(b, line, count, crate::host_tables::storage_change()) }
}
