//! Buffer APIs compose storage, undo, marks and notifications in Native order.
#![allow(clippy::too_many_arguments)]
use super::helpers::{self, Host as HelpersHost};
use crate::{
    allocation::{self, Arena},
    command::write_commands,
    cursor,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    extmark,
    input::mapping,
    lua::converter::executor,
    storage::{change, memline, undo, updates},
    value::{
        self,
        mbyte::Position,
        window::{self, WindowHost},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
unsafe extern "C" {
    fn strchr(text: *const u8, byte: i32) -> *mut u8;
    static reovim_window_host: u8;
    static reovim_memline_host: u8;
    static reovim_storage_update_host: u8;
    static reovim_storage_undo_host: u8;
    static reovim_storage_view_host: u8;
    static reovim_mark_host: u8;
    static reovim_extmark_host: u8;
    static reovim_mapping_host: u8;
    static reovim_lua_runtime_host: u8;
    static reovim_write_host: u8;
    static VIsual_mode: i32;
    fn aucmd_prepbuf(aco: *mut c_void, buf: *mut c_void);
    fn aucmd_restbuf(aco: *mut c_void);
    fn get_region_bytecount(buf: *mut c_void, sl: i32, el: i32, sc: i32, ec: i32) -> isize;
}
#[repr(C)]
pub struct AttachOptions {
    pub present: u64,
    pub on_lines: i32,
    pub on_bytes: i32,
    pub on_changedtick: i32,
    pub on_detach: i32,
    pub on_reload: i32,
    pub utf_sizes: bool,
    pub preview: bool,
}
#[repr(C)]
pub struct DeleteOptions {
    pub present: u64,
    pub force: bool,
    pub unload: bool,
}
#[repr(C)]
pub struct Host {
    pub helpers: *const HelpersHost,
    pub windows: *const WindowHost,
    pub lines: *const memline::Host,
    pub updates: *const updates::UpdateHost,
    pub undo: *const undo::UndoHost,
    pub changes: *const change::views::ViewHost,
    pub marks: *const value::marks::MarkHost,
    pub extmarks: *const extmark::Host,
    pub mapping: *const mapping::MappingHost,
    pub lua: *const executor::RuntimeHost,
    pub write: *const write_commands::WriteHost,
    pub fullname: usize,
    pub changedtick: usize,
    pub flush_count: usize,
    pub deleted_bytes: usize,
    pub deleted_bytes2: usize,
    pub old_undo: usize,
    pub new_undo: usize,
    pub undo_extmarks: usize,
    pub line_dirty: i32,
    pub meta_lines: i32,
    pub update_bits: [u64; 5],
    pub no_ref: i32,
    pub lua_channel: u64,
    pub vim_channel: u64,
    pub mark_flags: i32,
    pub mark_adjust: i32,
    pub extmark_noop: i32,
    pub extmark_undo: i32,
    pub valid_botline: i32,
    pub insert_mode: i32,
    pub visual_mode: *const i32,
    pub delete_actions: [i32; 2],
    pub buffer_first: i32,
    pub prep: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub restore: unsafe extern "C" fn(*mut c_void),
    pub region_bytes: unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32) -> isize,
}
unsafe extern "C-unwind" {
    fn lua_createtable(state: *mut c_void, array: i32, record: i32);
    fn lua_pushlstring(state: *mut c_void, text: *const u8, len: usize);
    fn lua_rawseti(state: *mut c_void, index: i32, key: i32);
}
unsafe fn read<T: Copy>(p: *mut c_void, o: usize) -> T {
    unsafe { p.byte_add(o).cast::<T>().read() }
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.byte_add(o).cast() }
}
unsafe fn find(h: &Host, id: i32, e: *mut Error) -> *mut c_void {
    unsafe { helpers::reovim_api_find_buffer_by_handle(h.helpers, id, e) }
}
unsafe fn error(h: &Host, e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&*h.helpers, e, 0, text) }
}
unsafe fn invalid(h: &Host, e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&*h.helpers, e, 1, text) }
}
unsafe fn range(h: &Host, e: *mut Error, name: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            h.helpers,
            e,
            name.as_ptr().cast(),
            c"out of range".as_ptr().cast(),
            0,
            false,
        )
    }
}
unsafe fn loaded(h: &Host, b: *mut c_void) -> bool {
    unsafe { !read::<*mut c_void>(b, (*h.windows).buffer_memfile).is_null() }
}
unsafe fn ensure_loaded(h: &Host, id: i32, e: *mut Error) -> *mut c_void {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return b;
        }
        if !loaded(h, b) && !window::reovim_buf_ensure_loaded(b, h.windows) {
            error(h, e, b"Failed to load buffer");
            return ptr::null_mut();
        }
        b
    }
}
unsafe fn count(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() || !loaded(h, b) {
            0
        } else {
            read::<i32>(b, (*h.windows).buf_lines) as i64
        }
    }
}
unsafe fn attach(
    h: &Host,
    c: u64,
    id: i32,
    send: bool,
    opts: *mut AttachOptions,
    e: *mut Error,
) -> bool {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return false;
        }
        let mut cb = updates::Callbacks {
            lines: h.no_ref,
            bytes: h.no_ref,
            tick: h.no_ref,
            detach: h.no_ref,
            reload: h.no_ref,
            utf_sizes: false,
            preview: false,
        };
        if c == h.lua_channel {
            let refs = [
                ptr::addr_of_mut!((*opts).on_lines),
                ptr::addr_of_mut!((*opts).on_bytes),
                ptr::addr_of_mut!((*opts).on_changedtick),
                ptr::addr_of_mut!((*opts).on_detach),
                ptr::addr_of_mut!((*opts).on_reload),
            ];
            let dest = [
                &mut cb.lines,
                &mut cb.bytes,
                &mut cb.tick,
                &mut cb.detach,
                &mut cb.reload,
            ];
            for i in 0..5 {
                if (*opts).present & h.update_bits[i] != 0 {
                    *dest[i] = *refs[i];
                    *refs[i] = h.no_ref;
                }
            }
            cb.utf_sizes = (*opts).utf_sizes;
            cb.preview = (*opts).preview;
        }
        updates::reovim_update_register(b, c, cb, send, h.updates)
    }
}
unsafe fn detach(h: &Host, c: u64, id: i32, e: *mut Error) -> bool {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return false;
        }
        updates::reovim_update_unregister(b, c, h.updates);
        true
    }
}
unsafe fn init_lines(h: &Host, state: *mut c_void, a: *mut Array, size: usize, arena: *mut Arena) {
    unsafe {
        if !state.is_null() {
            lua_createtable(state, size as i32, 0);
        } else {
            *a = helpers::reovim_api_arena_array(h.helpers, arena, size);
        }
    }
}
// Keep the replacement-only stack frame out of ordinary line reads.
#[inline(never)]
unsafe fn push_replaced_line(h: &Host, state: *mut c_void, s: *const u8, len: usize, first: usize) {
    unsafe {
        let mut inline = mem::MaybeUninit::<[u8; 4097]>::uninit();
        let tmp = if len <= 4096 {
            let p = inline.as_mut_ptr().cast::<u8>();
            if first == len - 1 {
                // strchr already proves every preceding byte is non-NUL.
                ptr::copy_nonoverlapping(s, p, len);
                *p.add(first) = 0;
            } else {
                let prefix = helpers::bytes(s).len().min(len);
                ptr::copy_nonoverlapping(s, p, first);
                // Copy and translate together; preserve bytes after the original first NUL.
                let input = core::slice::from_raw_parts(s.add(first), prefix - first);
                let output = core::slice::from_raw_parts_mut(p.add(first), prefix - first);
                for (dst, &src) in output.iter_mut().zip(input) {
                    *dst = if src == b'\n' { 0 } else { src };
                }
                ptr::copy_nonoverlapping(s.add(prefix), p.add(prefix), len - prefix);
            }
            *p.add(len) = 0;
            p
        } else {
            let p =
                allocation::reovim_xmemdupz(s.cast(), len, (*h.helpers).allocation).cast::<u8>();
            let prefix = helpers::bytes(p).len();
            *p.add(first) = 0;
            crate::text::reovim_text_memsub(p.add(first + 1), b'\n' as _, 0, prefix - first - 1);
            p
        };
        lua_pushlstring(state, tmp, len);
        if len > 4096 {
            allocation::reovim_xfree(tmp.cast(), (*h.helpers).allocation);
        }
    }
}
unsafe fn push_line(
    h: &Host,
    state: *mut c_void,
    a: *mut Array,
    s: *const u8,
    len: usize,
    idx: i32,
    replace: bool,
    arena: *mut Arena,
) {
    unsafe {
        if !state.is_null() {
            let first = if s.is_null() || !replace || len == 0 {
                len
            } else if len <= 32 {
                core::slice::from_raw_parts(s, len)
                    .iter()
                    .position(|&byte| matches!(byte, 0 | b'\n'))
                    .filter(|&i| *s.add(i) == b'\n')
                    .unwrap_or(len)
            } else {
                let newline = strchr(s, i32::from(b'\n'));
                if newline.is_null() {
                    len
                } else {
                    newline.offset_from(s) as usize
                }
            };
            if first < len {
                push_replaced_line(h, state, s, len, first);
            } else {
                lua_pushlstring(state, s, len);
            }
            lua_rawseti(state, -2, idx + 1);
        } else {
            let mut text = helpers::empty_string();
            if len > 0 {
                text = helpers::reovim_api_arena_string(
                    h.helpers,
                    arena,
                    String {
                        data: s.cast_mut(),
                        size: len,
                    },
                );
                if replace {
                    if len < 16 {
                        // Preserve the original first-NUL boundary while translating
                        // short lines in one pass instead of scanning and calling out.
                        for byte in core::slice::from_raw_parts_mut(text.data, len) {
                            if *byte == 0 {
                                break;
                            }
                            if *byte == b'\n' {
                                *byte = 0;
                            }
                        }
                    } else {
                        let first = strchr(text.data, i32::from(b'\n'));
                        if !first.is_null() {
                            // Both searches stop at the original first NUL.
                            if strchr(first.add(1), i32::from(b'\n')).is_null() {
                                *first = 0;
                            } else {
                                let prefix = helpers::bytes(text.data).len();
                                for byte in core::slice::from_raw_parts_mut(text.data, prefix) {
                                    *byte = if *byte == b'\n' { 0 } else { *byte };
                                }
                            }
                        }
                    }
                }
            }
            (*a).items.add((*a).size).write(Object {
                kind: 4,
                data: ApiData { string: text },
            });
            (*a).size += 1;
        }
    }
}
unsafe fn collect(
    h: &Host,
    b: *mut c_void,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    a: *mut Array,
    state: *mut c_void,
    arena: *mut Arena,
) {
    unsafe {
        for i in 0..n {
            let line = start + i as i32;
            let s = memline::reovim_ml_get_buf(b, line, h.lines);
            let len = memline::reovim_ml_get_length(b, line, h.lines) as usize;
            push_line(h, state, a, s, len, idx + i as i32, replace, arena);
        }
    }
}
unsafe fn get_lines(
    h: &Host,
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    arena: *mut Arena,
    state: *mut c_void,
    e: *mut Error,
) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let b = find(h, id, e);
        if b.is_null() || !loaded(h, b) {
            return out;
        }
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(h.helpers, b, start, true, &mut oob);
        let end = helpers::reovim_api_normalize_index(h.helpers, b, end, true, &mut oob);
        if strict && oob {
            invalid(h, e, b"Index out of bounds");
            return out;
        }
        if start >= end {
            return out;
        }
        let size = (end - start) as usize;
        init_lines(h, state, &mut out, size, arena);
        collect(
            h,
            b,
            size,
            start as i32,
            0,
            c != h.vim_channel,
            &mut out,
            state,
            arena,
        );
        out
    }
}
unsafe fn get_text(
    h: &Host,
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    _opts: *const u8,
    arena: *mut Arena,
    state: *mut c_void,
    e: *mut Error,
) -> Array {
    unsafe {
        let mut out = helpers::empty_array();
        let b = find(h, id, e);
        if b.is_null() || !loaded(h, b) {
            return out;
        }
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(h.helpers, b, sr, false, &mut oob);
        let er = helpers::reovim_api_normalize_index(h.helpers, b, er, false, &mut oob);
        if oob {
            invalid(h, e, b"Index out of bounds");
            return out;
        }
        if sr > er {
            invalid(h, e, b"'start' is higher than 'end'");
            return out;
        }
        let size = (er - sr + 1) as usize;
        let replace = c != h.vim_channel;
        init_lines(h, state, &mut out, size, arena);
        if sr == er {
            let line = helpers::reovim_api_buf_get_text(h.helpers, b, sr, sc, ec, e);
            if (*e).kind != -1 {
                return helpers::empty_array();
            }
            push_line(h, state, &mut out, line.data, line.size, 0, replace, arena);
            return out;
        }
        let first =
            helpers::reovim_api_buf_get_text(h.helpers, b, sr, sc, (*h.helpers).max_column - 1, e);
        if (*e).kind != -1 {
            return helpers::empty_array();
        }
        push_line(
            h, state, &mut out, first.data, first.size, 0, replace, arena,
        );
        if size > 2 {
            collect(
                h,
                b,
                size - 2,
                sr as i32 + 1,
                1,
                replace,
                &mut out,
                state,
                arena,
            );
        }
        let last = helpers::reovim_api_buf_get_text(h.helpers, b, er, 0, ec, e);
        if (*e).kind != -1 {
            return helpers::empty_array();
        }
        push_line(
            h,
            state,
            &mut out,
            last.data,
            last.size,
            size as i32 - 1,
            replace,
            arena,
        );
        out
    }
}
unsafe fn fix_cursor(h: &Host, win: *mut c_void, lo: i32, hi: i32, extra: i32) {
    unsafe {
        let w = &*h.windows;
        let viewport = (*w.mouse).viewport;
        let cur = (*viewport).cursor;
        let p = field::<Position>(win, w.win_cursor);
        if (*p).line >= lo {
            if (*p).line >= hi {
                (*p).line += extra;
            } else if extra < 0 {
                cursor::reovim_check_cursor_lnum(win, cur);
            }
            cursor::reovim_check_cursor_col(win, cur);
            cursor::viewport::reovim_changed_cline_bef_curs(win, viewport);
            *field::<i32>(win, w.win_valid) &= !h.valid_botline;
            cursor::viewport::scroll::reovim_update_topline(win, (*viewport).scroll);
        } else {
            cursor::viewport::reovim_invalidate_botline_win(win, viewport);
        }
    }
}
unsafe fn fix_position(
    h: &Host,
    b: *mut c_void,
    p: *mut Position,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
    mode: i32,
) {
    unsafe {
        if (*p).line < sr {
            return;
        }
        let old_rows = er - sr + 1;
        let shift = new_rows - old_rows;
        if (*p).line > er {
            (*p).line += shift;
            return;
        }
        let change_start = if new_rows == 1 { sc } else { 0 };
        let change_end = change_start + new_cols;
        if (*p).line == er && (*p).col + mode > ec {
            (*p).line += shift;
            (*p).col += change_end - ec;
            return;
        }
        let old = (*p).extra;
        (*p).col += (*p).extra;
        (*p).extra = 0;
        let end = sr + new_rows - 1;
        if (*p).line > end {
            (*p).line = end;
            let len = memline::reovim_ml_get_length(b, end, h.lines);
            if (*p).col < len {
                (*p).col = len;
            }
        }
        if (*p).line == end && (*p).col > change_end && old == 0 {
            (*p).col = change_end;
            if (*p).col - mode >= change_start {
                (*p).col -= mode;
            }
        }
    }
}
unsafe fn fix_columns(
    h: &Host,
    win: *mut c_void,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
) {
    unsafe {
        let w = &*h.windows;
        let viewport = (*w.mouse).viewport;
        let cur = (*viewport).cursor;
        let mode = if win == *w.current_win && *(*cur).state & h.insert_mode != 0 {
            0
        } else {
            1
        };
        fix_position(
            h,
            read(win, w.win_buffer),
            field(win, w.win_cursor),
            sr,
            sc,
            er,
            ec,
            new_rows,
            new_cols,
            mode,
        );
        cursor::reovim_check_cursor_col(win, cur);
        cursor::viewport::reovim_changed_cline_bef_curs(win, viewport);
        cursor::viewport::reovim_invalidate_botline_win(win, viewport);
    }
}
unsafe fn copy_line(h: &Host, arena: *mut Arena, text: String) -> *mut u8 {
    unsafe {
        let p = allocation::reovim_arena_memdupz(
            arena,
            text.data.cast(),
            text.size,
            (*h.helpers).allocation,
        )
        .cast::<u8>();
        crate::text::reovim_text_memsub(p, 0, b'\n' as _, text.size);
        p
    }
}
unsafe fn mutate_after_undo<const COUNT_BYTES: bool>(
    h: &Host,
    b: *mut c_void,
    start: i64,
    end: i64,
    lines: *mut *mut u8,
    new_len: usize,
    e: *mut Error,
) -> Option<(i32, isize)> {
    unsafe {
        let old_len = (end - start) as usize;
        let to_delete = old_len.saturating_sub(new_len);
        let mut extra = 0i32;
        for _ in 0..to_delete {
            if memline::reovim_ml_delete_buffer(b, start as i32, false, h.lines) == 0 {
                error(h, e, b"Failed to delete line");
                return None;
            }
        }
        extra -= to_delete as i32;
        let replace = old_len.min(new_len);
        let mut bytes = 0isize;
        for i in 0..replace {
            let n = start + i as i64;
            if n >= (*h.helpers).max_line {
                invalid(h, e, b"Index out of bounds");
                return None;
            }
            let line = *lines.add(i);
            if memline::reovim_ml_replace_buf(b, n as i32, line, false, true, h.lines) == 0 {
                error(h, e, b"Failed to replace line");
                return None;
            }
            if COUNT_BYTES {
                bytes += helpers::bytes(line).len() as isize + 1;
            }
        }
        for i in replace..new_len {
            let n = start + i as i64 - 1;
            if n >= (*h.helpers).max_line {
                invalid(h, e, b"Index out of bounds");
                return None;
            }
            let line = *lines.add(i);
            if memline::reovim_ml_append_buffer(b, n as i32, line, 0, false, h.lines) == 0 {
                error(h, e, b"Failed to insert line");
                return None;
            }
            if COUNT_BYTES {
                bytes += helpers::bytes(line).len() as isize + 1;
            }
            extra += 1;
        }
        Some((extra, bytes))
    }
}
unsafe fn set_lines(
    h: &Host,
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    replacement: Array,
    arena: *mut Arena,
    e: *mut Error,
) {
    unsafe {
        let b = ensure_loaded(h, id, e);
        if b.is_null() {
            return;
        }
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(h.helpers, b, start, true, &mut oob);
        let end = helpers::reovim_api_normalize_index(h.helpers, b, end, true, &mut oob);
        if strict && oob {
            invalid(h, e, b"Index out of bounds");
            return;
        }
        if start > end {
            invalid(h, e, b"'start' is higher than 'end'");
            return;
        }
        if !helpers::reovim_api_check_string_array(
            h.helpers,
            replacement,
            c"replacement string".as_ptr().cast(),
            c != h.vim_channel,
            e,
        ) {
            return;
        }
        let n = replacement.size;
        let lines = if n == 0 {
            ptr::null_mut()
        } else {
            allocation::reovim_arena_alloc(
                arena,
                n * mem::size_of::<*mut u8>(),
                true,
                (*h.helpers).allocation,
            )
            .cast::<*mut u8>()
        };
        for i in 0..n {
            *lines.add(i) = copy_line(h, arena, (*replacement.items.add(i)).data.string);
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        // get_region_bytecount follows modifiable and undo checks in the Native flow.
        if read::<i32>(b, (*h.windows).buffer_modifiable) == 0 {
            error(h, e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(b, start as i32 - 1, end as i32, h.undo) == 0 {
            error(h, e, b"Failed to save undo information");
        } else {
            let deleted = (h.region_bytes)(b, start as i32, end as i32, 0, 0);
            if let Some((extra, inserted)) =
                mutate_after_undo::<true>(h, b, start, end, lines, n, e)
            {
                value::marks::reovim_mark_adjust_buf(
                    b,
                    start as i32,
                    end as i32 - 1,
                    if end > start {
                        (*h.helpers).max_line as i32
                    } else {
                        0
                    },
                    extra,
                    true,
                    h.mark_adjust,
                    h.extmark_noop,
                    h.marks,
                );
                let w = &*h.windows;
                let cur = (*(*w.mouse).viewport).cursor;
                if *(*cur).visual_active
                    && b == *w.current_buf
                    && (*(*cur).visual).line >= start as i32
                {
                    if (*(*cur).visual).line >= end as i32 {
                        (*(*cur).visual).line += extra;
                    }
                    cursor::reovim_check_visual_pos(cur);
                }
                extmark::extmark_splice(
                    b,
                    start as i32 - 1,
                    0,
                    (end - start) as i32,
                    0,
                    deleted,
                    n as i32,
                    0,
                    inserted,
                    h.extmark_undo,
                    &*h.extmarks,
                );
                change::views::reovim_change_lines(
                    b,
                    start as i32,
                    0,
                    end as i32,
                    extra,
                    true,
                    h.changes,
                );
                let mut tab = *w.first_tab;
                while !tab.is_null() {
                    // The active tab's window list lives in firstwin, not tp_firstwin.
                    let mut win = if tab == *w.current_tab {
                        *w.first_win
                    } else {
                        read::<*mut c_void>(tab, w.tab_first)
                    };
                    while !win.is_null() {
                        if read::<*mut c_void>(win, w.win_buffer) == b {
                            fix_cursor(h, win, start as i32, end as i32, extra);
                        }
                        win = read(win, w.win_next);
                    }
                    tab = read(tab, w.tab_next);
                }
            }
        }
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
    }
}
unsafe fn set_text(
    h: &Host,
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    mut replacement: Array,
    arena: *mut Arena,
    e: *mut Error,
) {
    unsafe {
        let mut scratch = Object {
            kind: 4,
            data: ApiData {
                string: String {
                    data: c"".as_ptr().cast_mut().cast(),
                    size: 0,
                },
            },
        };
        if replacement.size == 0 {
            replacement = Array {
                size: 1,
                capacity: 1,
                items: &mut scratch,
            };
        }
        let b = ensure_loaded(h, id, e);
        if b.is_null() {
            return;
        }
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(h.helpers, b, sr, false, &mut oob);
        if oob {
            range(h, e, c"start_row");
            return;
        }
        let er = helpers::reovim_api_normalize_index(h.helpers, b, er, false, &mut oob);
        if oob {
            range(h, e, c"end_row");
            return;
        }
        // Another line lookup can release its cache: copy before the next lookup.
        let text = memline::reovim_ml_get_buf(b, sr as i32, h.lines);
        let slen = memline::reovim_ml_get_length(b, sr as i32, h.lines);
        let sc = if sc < 0 { slen as i64 + sc + 1 } else { sc };
        if sc < 0 || sc > slen as i64 {
            range(h, e, c"start_col");
            return;
        }
        let start = allocation::reovim_arena_memdupz(
            arena,
            text.cast(),
            sc as usize,
            (*h.helpers).allocation,
        )
        .cast::<u8>();
        let text = memline::reovim_ml_get_buf(b, er as i32, h.lines);
        let elen = memline::reovim_ml_get_length(b, er as i32, h.lines);
        let ec = if ec < 0 { elen as i64 + ec + 1 } else { ec };
        if ec < 0 || ec > elen as i64 {
            range(h, e, c"end_col");
            return;
        }
        let end = allocation::reovim_arena_memdupz(
            arena,
            text.add(ec as usize).cast(),
            (elen as i64 - ec) as usize,
            (*h.helpers).allocation,
        )
        .cast::<u8>();
        if sr > er || (sr == er && sc > ec) {
            invalid(h, e, b"'start' is higher than 'end'");
            return;
        }
        if !helpers::reovim_api_check_string_array(
            h.helpers,
            replacement,
            c"replacement string".as_ptr().cast(),
            c != h.vim_channel,
            e,
        ) {
            return;
        }
        let n = replacement.size;
        let mut old_byte = 0isize;
        if sr == er {
            old_byte = (ec - sc) as isize;
        } else {
            old_byte += (slen as i64 - sc) as isize;
            for i in 1..er - sr {
                old_byte += memline::reovim_ml_get_length(b, (sr + i) as i32, h.lines) as isize + 1;
            }
            old_byte += ec as isize + 1;
        }
        let first_item = (*replacement.items).data.string;
        let last_item = (*replacement.items.add(n - 1)).data.string;
        let tail = (elen as i64 - ec) as usize;
        let firstlen = sc as usize + first_item.size + if n == 1 { tail } else { 0 };
        let first = allocation::reovim_arena_allocz(arena, firstlen, (*h.helpers).allocation);
        if sc > 0 {
            ptr::copy_nonoverlapping(start, first, sc as usize);
        }
        if first_item.size > 0 {
            ptr::copy_nonoverlapping(first_item.data, first.add(sc as usize), first_item.size);
        }
        for i in 0..first_item.size {
            if *first.add(sc as usize + i) == 0 {
                *first.add(sc as usize + i) = b'\n';
            }
        }
        let mut last = ptr::null_mut();
        if n == 1 {
            if tail > 0 {
                ptr::copy_nonoverlapping(end, first.add(sc as usize + first_item.size), tail);
            }
        } else {
            last = allocation::reovim_arena_allocz(
                arena,
                last_item.size + tail,
                (*h.helpers).allocation,
            );
            if last_item.size > 0 {
                ptr::copy_nonoverlapping(last_item.data, last, last_item.size);
            }
            for i in 0..last_item.size {
                if *last.add(i) == 0 {
                    *last.add(i) = b'\n';
                }
            }
            if tail > 0 {
                ptr::copy_nonoverlapping(end, last.add(last_item.size), tail);
            }
        }
        let lines = allocation::reovim_arena_alloc(
            arena,
            n * mem::size_of::<*mut u8>(),
            true,
            (*h.helpers).allocation,
        )
        .cast::<*mut u8>();
        *lines = first;
        let mut new_byte = first_item.size as isize;
        for i in 1..n - 1 {
            let item = (*replacement.items.add(i)).data.string;
            *lines.add(i) = copy_line(h, arena, item);
            new_byte += item.size as isize + 1;
        }
        if n > 1 {
            *lines.add(n - 1) = last;
            new_byte += last_item.size as isize + 1;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        if read::<i32>(b, (*h.windows).buffer_modifiable) == 0 {
            error(h, e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(b, sr as i32 - 1, er as i32 + 1, h.undo) == 0 {
            error(h, e, b"Failed to save undo information");
        } else if let Some((extra, _)) = mutate_after_undo::<false>(h, b, sr, er + 1, lines, n, e) {
            let extent = (ec - if er == sr { sc } else { 0 }) as i32;
            let w = &*h.windows;
            value::marks::reovim_mark_adjust_buf(
                b,
                sr as i32,
                er as i32 - 1,
                (*h.helpers).max_line as i32,
                extra,
                true,
                h.mark_adjust,
                h.extmark_noop,
                h.marks,
            );
            let cur = (*(*w.mouse).viewport).cursor;
            if *(*cur).visual_active && b == *w.current_buf && *h.visual_mode != 22 {
                fix_position(
                    h,
                    b,
                    (*cur).visual,
                    sr as i32,
                    sc as i32,
                    er as i32,
                    ec as i32,
                    n as i32,
                    last_item.size as i32,
                    1,
                );
                cursor::reovim_check_visual_pos(cur);
            }
            extmark::extmark_splice(
                b,
                sr as i32 - 1,
                sc as i32,
                (er - sr) as i32,
                extent,
                old_byte,
                n as i32 - 1,
                last_item.size as i32,
                new_byte,
                h.extmark_undo,
                &*h.extmarks,
            );
            change::views::reovim_change_lines(
                b,
                sr as i32,
                sc as i32,
                er as i32 + 1,
                extra,
                true,
                h.changes,
            );
            let mut tab = *w.first_tab;
            while !tab.is_null() {
                // The active tab's window list lives in firstwin, not tp_firstwin.
                let mut win = if tab == *w.current_tab {
                    *w.first_win
                } else {
                    read::<*mut c_void>(tab, w.tab_first)
                };
                while !win.is_null() {
                    if read::<*mut c_void>(win, w.win_buffer) == b {
                        let pos = read::<Position>(win, w.win_cursor);
                        if pos.line >= sr as i32 && pos.line <= er as i32 {
                            fix_columns(
                                h,
                                win,
                                sr as i32,
                                sc as i32,
                                er as i32,
                                ec as i32,
                                n as i32,
                                last_item.size as i32,
                            );
                        } else {
                            fix_cursor(h, win, sr as i32, er as i32, extra);
                        }
                    }
                    win = read(win, w.win_next);
                }
                tab = read(tab, w.tab_next);
            }
        }
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
    }
}
unsafe fn offset(h: &Host, id: i32, index: i64, e: *mut Error) -> i64 {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return 0;
        }
        if !loaded(h, b) {
            return -1;
        }
        if index < 0 || index > read::<i32>(b, (*h.windows).buf_lines) as i64 {
            invalid(h, e, b"Index out of bounds");
            return 0;
        }
        memline::reovim_ml_find_offset(b, index as i32 + 1, ptr::null_mut(), true, h.lines) as i64
    }
}
unsafe fn get_var(h: &Host, id: i32, name: String, arena: *mut Arena, e: *mut Error) -> Object {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return helpers::nil();
        }
        helpers::reovim_api_dict_get_value(
            h.helpers,
            read(b, (*h.windows).buffer_vars),
            name,
            arena,
            e,
        )
    }
}
unsafe fn set_var(h: &Host, id: i32, name: String, value: Object, e: *mut Error) {
    unsafe {
        let b = find(h, id, e);
        if !b.is_null() {
            helpers::reovim_api_dict_set_var(
                h.helpers,
                read(b, (*h.windows).buffer_vars),
                name,
                value,
                false,
                false,
                ptr::null_mut(),
                e,
            );
        }
    }
}
unsafe fn del_var(h: &Host, id: i32, name: String, e: *mut Error) {
    unsafe {
        let b = find(h, id, e);
        if !b.is_null() {
            helpers::reovim_api_dict_set_var(
                h.helpers,
                read(b, (*h.windows).buffer_vars),
                name,
                helpers::nil(),
                true,
                false,
                ptr::null_mut(),
                e,
            );
        }
    }
}
unsafe fn tick(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            -1
        } else {
            read(b, h.changedtick)
        }
    }
}
unsafe fn get_keymap(h: &Host, id: i32, mode: String, arena: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return helpers::empty_array();
        }
        mapping::reovim_keymap_array(mode, b, arena.cast(), h.mapping)
    }
}
unsafe fn set_keymap(
    h: &Host,
    c: u64,
    id: i32,
    mode: String,
    lhs: String,
    rhs: String,
    opts: *mut mapping::KeymapOptions,
    e: *mut Error,
) {
    unsafe { mapping::reovim_modify_keymap(c, id, false, mode, lhs, rhs, opts, e, h.mapping) }
}
unsafe fn del_keymap(h: &Host, c: u64, id: i32, mode: String, lhs: String, e: *mut Error) {
    unsafe {
        mapping::reovim_modify_keymap(
            c,
            id,
            true,
            mode,
            lhs,
            String {
                data: c"".as_ptr().cast_mut().cast(),
                size: 0,
            },
            ptr::null_mut(),
            e,
            h.mapping,
        )
    }
}
unsafe fn name(h: &Host, id: i32, e: *mut Error) -> String {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return helpers::empty_string();
        }
        let name = read::<*mut u8>(b, h.fullname);
        helpers::reovim_api_cstr_as_string(name)
    }
}
unsafe fn set_name(h: &Host, id: i32, name: String, e: *mut Error, scratch: *mut c_void) {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        let w = &*h.windows;
        let is_current = b == *w.current_buf;
        let acd = *w.acd;
        if !is_current {
            *w.redrawing_disabled += 1;
            *w.acd.cast_mut() = 0;
        }
        (h.prep)(scratch, b);
        let ret = write_commands::reovim_write_rename(name.data, h.write);
        (h.restore)(scratch);
        if !is_current {
            *w.redrawing_disabled -= 1;
            *w.acd.cast_mut() = acd;
        }
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
        if (*e).kind != -1 {
            return;
        }
        if ret == 0 {
            error(h, e, b"Failed to rename buffer");
        }
    }
}
unsafe fn is_loaded(h: &Host, id: i32) -> bool {
    unsafe {
        let mut stub = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = find(h, id, &mut stub);
        helpers::reovim_api_api_clear_error(h.helpers, &mut stub);
        !b.is_null() && loaded(h, b)
    }
}
unsafe fn is_valid(h: &Host, id: i32) -> bool {
    unsafe {
        let mut stub = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = find(h, id, &mut stub);
        helpers::reovim_api_api_clear_error(h.helpers, &mut stub);
        !b.is_null()
    }
}
unsafe fn delete(h: &Host, id: i32, opts: *const DeleteOptions, e: *mut Error) {
    unsafe {
        let b = find(h, id, e);
        if (*e).kind != -1 {
            return;
        }
        let w = &*h.windows;
        let result = window::reovim_do_buffer_ext(
            h.delete_actions[usize::from((*opts).unload)],
            h.buffer_first,
            1,
            read(b, w.buf_number),
            if (*opts).force {
                w.force_buffer_flag
            } else {
                0
            },
            h.windows,
        );
        if result == 0 {
            error(h, e, b"Failed to unload buffer.");
        }
    }
}
unsafe fn mark_name(h: &Host, name: String, e: *mut Error) -> bool {
    unsafe {
        if name.size != 1 {
            helpers::reovim_api_api_err_invalid(
                h.helpers,
                e,
                c"mark name (must be a single char)".as_ptr().cast(),
                name.data,
                0,
                true,
            );
            return false;
        }
        true
    }
}
unsafe fn find_mark(
    h: &Host,
    b: *mut c_void,
    name: String,
    e: *mut Error,
) -> *mut value::marks::Mark {
    unsafe {
        let mark = value::marks::reovim_mark_get(
            b,
            *(*h.windows).current_win,
            ptr::null_mut(),
            h.mark_flags,
            *name.data as i32,
            h.marks,
        );
        if mark.is_null() {
            helpers::reovim_api_api_err_invalid(
                h.helpers,
                e,
                c"mark name".as_ptr().cast(),
                name.data,
                0,
                true,
            );
        }
        mark
    }
}
unsafe fn del_mark(h: &Host, id: i32, name: String, e: *mut Error) -> bool {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() || !mark_name(h, name, e) {
            return false;
        }
        let m = find_mark(h, b, name, e);
        if m.is_null() {
            return false;
        }
        if (*m).position.line != 0 && (*m).number == read::<i32>(b, (*h.windows).buf_number) {
            helpers::reovim_api_set_mark(h.helpers, b, name, 0, 0, e)
        } else {
            false
        }
    }
}
unsafe fn set_mark(
    h: &Host,
    id: i32,
    name: String,
    line: i64,
    col: i64,
    _opts: *const u8,
    e: *mut Error,
) -> bool {
    unsafe {
        let b = ensure_loaded(h, id, e);
        if b.is_null() || !mark_name(h, name, e) {
            return false;
        }
        helpers::reovim_api_set_mark(h.helpers, b, name, line, col, e)
    }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
unsafe fn get_mark(h: &Host, id: i32, name: String, arena: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() || !mark_name(h, name, e) {
            return helpers::empty_array();
        }
        let m = find_mark(h, b, name, e);
        if m.is_null() {
            return helpers::empty_array();
        }
        let (line, col) = if (*m).number == read::<i32>(b, (*h.windows).buf_number) {
            ((*m).position.line, (*m).position.col)
        } else {
            (0, 0)
        };
        let mut out = helpers::reovim_api_arena_array(h.helpers, arena, 2);
        out.items.write(integer(line as i64));
        out.items.add(1).write(integer(col as i64));
        out.size = 2;
        out
    }
}
unsafe fn call(h: &Host, id: i32, fun: i32, e: *mut Error, scratch: *mut c_void) -> Object {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return helpers::nil();
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        (h.prep)(scratch, b);
        let out = executor::reovim_lua_call_ref(
            fun,
            ptr::null(),
            helpers::empty_array(),
            2,
            ptr::null_mut(),
            e,
            h.lua,
        );
        (h.restore)(scratch);
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
        out
    }
}
unsafe fn put(d: *mut Dict, key: &CStr, value: Object) {
    unsafe {
        (*d).items.add((*d).size).write(Pair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        (*d).size += 1;
    }
}
unsafe fn stats(h: &Host, id: i32, arena: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let b = find(h, id, e);
        if b.is_null() {
            return helpers::empty_dict();
        }
        let mut out = helpers::reovim_api_arena_dict(h.helpers, arena, 7);
        put(
            &mut out,
            c"flush_count",
            integer(read::<i32>(b, h.flush_count) as i64),
        );
        let l = field::<memline::Lines>(b, (*h.lines).lines_offset);
        put(&mut out, c"current_lnum", integer((*l).number as i64));
        put(
            &mut out,
            c"line_dirty",
            Object {
                kind: 1,
                data: ApiData {
                    boolean: (*l).flags & h.line_dirty != 0,
                },
            },
        );
        put(
            &mut out,
            c"dirty_bytes",
            integer(read::<isize>(b, h.deleted_bytes) as i64),
        );
        put(
            &mut out,
            c"dirty_bytes2",
            integer(read::<isize>(b, h.deleted_bytes2) as i64),
        );
        put(
            &mut out,
            c"virt_blocks",
            integer(((*h.changes).metadata)(b, h.meta_lines) as i64),
        );
        let old = read::<*mut c_void>(b, h.old_undo);
        let u = if old.is_null() {
            read::<*mut c_void>(b, h.new_undo)
        } else {
            old
        };
        if !u.is_null() {
            put(
                &mut out,
                c"uhp_extmark_size",
                integer(read::<usize>(u, h.undo_extmarks) as i64),
            );
        }
        out
    }
}
macro_rules! export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Host/arguments retain the original Native API ABI and buffer ownership contract.
 #[unsafe(no_mangle)] pub unsafe extern "C-unwind" fn $name(h:*const Host,$($arg:$ty),*)->$ret{unsafe{$kernel(&*h,$($arg),*)}}
}}
export!(reovim_api_buffer_ensure_loaded,ensure_loaded,(id:i32,e:*mut Error)->*mut c_void);
export!(reovim_api_buffer_get_lines,get_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
export!(reovim_api_buffer_set_lines,set_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:*mut Arena,e:*mut Error)->());
unsafe fn legacy_index(i: i64) -> i64 {
    if i < 0 { i.wrapping_sub(1) } else { i }
}
unsafe fn legacy_get(h: &Host, id: i32, index: i64, arena: *mut Arena, e: *mut Error) -> String {
    unsafe {
        let index = legacy_index(index);
        let out = get_lines(
            h,
            0,
            id,
            index,
            index.wrapping_add(1),
            true,
            arena,
            ptr::null_mut(),
            e,
        );
        if (*e).kind == -1 && out.size > 0 {
            (*out.items).data.string
        } else {
            helpers::empty_string()
        }
    }
}
unsafe fn legacy_set(
    h: &Host,
    id: i32,
    index: i64,
    line: String,
    arena: *mut Arena,
    e: *mut Error,
) {
    unsafe {
        let mut object = Object {
            kind: 4,
            data: ApiData { string: line },
        };
        let index = legacy_index(index);
        set_lines(
            h,
            0,
            id,
            index,
            index.wrapping_add(1),
            true,
            Array {
                items: &mut object,
                size: 1,
                capacity: 0,
            },
            arena,
            e,
        )
    }
}
unsafe fn legacy_del(h: &Host, id: i32, index: i64, arena: *mut Arena, e: *mut Error) {
    unsafe {
        let index = legacy_index(index);
        set_lines(
            h,
            0,
            id,
            index,
            index.wrapping_add(1),
            true,
            helpers::empty_array(),
            arena,
            e,
        )
    }
}
export!(reovim_api_buffer_legacy_get_line,legacy_get,(id:i32,index:i64,arena:*mut Arena,e:*mut Error)->String);
export!(reovim_api_buffer_legacy_set_line,legacy_set,(id:i32,index:i64,line:String,arena:*mut Arena,e:*mut Error)->());
export!(reovim_api_buffer_legacy_del_line,legacy_del,(id:i32,index:i64,arena:*mut Arena,e:*mut Error)->());
unsafe extern "C" {}
/// # Safety
/// Actual Native update service buffers, arrays, Lua state and arena must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_api_buffer_collect_native(
    b: *mut c_void,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    a: *mut Array,
    state: *mut c_void,
    arena: *mut Arena,
) {
    unsafe {
        collect(
            &crate::api::buffer::reovim_api_buffer_host,
            b,
            n,
            start,
            idx,
            replace,
            a,
            state,
            arena,
        )
    }
}

/// # Safety
/// `out` holds `capacity` values; it may be null only at zero capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_buffer_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        mem::size_of::<AttachOptions>(),
        mem::align_of::<AttachOptions>(),
        mem::offset_of!(AttachOptions, present),
        mem::offset_of!(AttachOptions, on_lines),
        mem::offset_of!(AttachOptions, on_bytes),
        mem::offset_of!(AttachOptions, on_changedtick),
        mem::offset_of!(AttachOptions, on_detach),
        mem::offset_of!(AttachOptions, on_reload),
        mem::offset_of!(AttachOptions, utf_sizes),
        mem::offset_of!(AttachOptions, preview),
        mem::size_of::<DeleteOptions>(),
        mem::align_of::<DeleteOptions>(),
        mem::offset_of!(DeleteOptions, present),
        mem::offset_of!(DeleteOptions, force),
        mem::offset_of!(DeleteOptions, unload),
        mem::size_of::<Host>(),
        mem::align_of::<Host>(),
        mem::offset_of!(Host, helpers),
        mem::offset_of!(Host, windows),
        mem::offset_of!(Host, lines),
        mem::offset_of!(Host, updates),
        mem::offset_of!(Host, undo),
        mem::offset_of!(Host, changes),
        mem::offset_of!(Host, marks),
        mem::offset_of!(Host, extmarks),
        mem::offset_of!(Host, mapping),
        mem::offset_of!(Host, lua),
        mem::offset_of!(Host, write),
        mem::offset_of!(Host, fullname),
        mem::offset_of!(Host, changedtick),
        mem::offset_of!(Host, flush_count),
        mem::offset_of!(Host, deleted_bytes),
        mem::offset_of!(Host, deleted_bytes2),
        mem::offset_of!(Host, old_undo),
        mem::offset_of!(Host, new_undo),
        mem::offset_of!(Host, undo_extmarks),
        mem::offset_of!(Host, line_dirty),
        mem::offset_of!(Host, meta_lines),
        mem::offset_of!(Host, update_bits),
        mem::offset_of!(Host, no_ref),
        mem::offset_of!(Host, lua_channel),
        mem::offset_of!(Host, vim_channel),
        mem::offset_of!(Host, mark_flags),
        mem::offset_of!(Host, mark_adjust),
        mem::offset_of!(Host, extmark_noop),
        mem::offset_of!(Host, extmark_undo),
        mem::offset_of!(Host, valid_botline),
        mem::offset_of!(Host, insert_mode),
        mem::offset_of!(Host, visual_mode),
        mem::offset_of!(Host, delete_actions),
        mem::offset_of!(Host, buffer_first),
        mem::offset_of!(Host, prep),
        mem::offset_of!(Host, restore),
        mem::offset_of!(Host, region_bytes),
        mem::size_of::<updates::Callbacks>(),
        mem::align_of::<updates::Callbacks>(),
        mem::offset_of!(updates::Callbacks, lines),
        mem::offset_of!(updates::Callbacks, bytes),
        mem::offset_of!(updates::Callbacks, tick),
        mem::offset_of!(updates::Callbacks, detach),
        mem::offset_of!(updates::Callbacks, reload),
        mem::offset_of!(updates::Callbacks, utf_sizes),
        mem::offset_of!(updates::Callbacks, preview),
        mem::size_of::<Position>(),
        mem::align_of::<Position>(),
        mem::offset_of!(Position, line),
        mem::offset_of!(Position, col),
        mem::offset_of!(Position, extra),
        mem::size_of::<value::marks::Mark>(),
        mem::align_of::<value::marks::Mark>(),
        mem::offset_of!(value::marks::Mark, position),
        mem::offset_of!(value::marks::Mark, number),
        mem::offset_of!(value::marks::Mark, timestamp),
        mem::offset_of!(value::marks::Mark, view),
        mem::offset_of!(value::marks::Mark, additional),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

// Retired `api/buffer.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for Host {}
/// `reovim_api_buffer_host` from the retired `api/buffer.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_buffer_host: Host = Host {
    helpers: (&raw const crate::api::helpers::reovim_api_helpers_host).cast(),
    windows: (&raw const reovim_window_host).cast(),
    lines: (&raw const reovim_memline_host).cast(),
    updates: (&raw const reovim_storage_update_host).cast(),
    undo: (&raw const reovim_storage_undo_host).cast(),
    changes: (&raw const reovim_storage_view_host).cast(),
    marks: (&raw const reovim_mark_host).cast(),
    extmarks: (&raw const reovim_extmark_host).cast(),
    mapping: (&raw const reovim_mapping_host).cast(),
    lua: (&raw const reovim_lua_runtime_host).cast(),
    write: (&raw const reovim_write_host).cast(),
    fullname: 160,
    changedtick: 224,
    flush_count: 12744,
    deleted_bytes: 12712,
    deleted_bytes2: 12720,
    old_undo: 7768,
    new_undo: 7760,
    undo_extmarks: 1120,
    line_dirty: 2,
    meta_lines: 1,
    update_bits: [1 << 3, 1 << 2, 1 << 7, 1 << 5, 1 << 6],
    no_ref: -2,
    lua_channel: (1 << 63) + 1,
    vim_channel: 1 << 63,
    mark_flags: 2,
    mark_adjust: 1,
    extmark_noop: 0,
    extmark_undo: 1,
    valid_botline: 64,
    insert_mode: 16,
    visual_mode: &raw const VIsual_mode,
    delete_actions: [4, 2],
    buffer_first: 1,
    prep: aucmd_prepbuf,
    restore: aucmd_restbuf,
    region_bytes: get_region_bytecount,
};
/// `sizeof`/`_Alignof` of `aco_save_T` (56/8) rounded to the scratch below.
#[repr(C, align(8))]
pub(crate) struct AcoSave(mem::MaybeUninit<[u8; 56]>);
/// Scratch layout exported for `tests/api_retired_buffer_verify.py`:
/// `aco_save_T` size/align and `win_execute_T` size/align.
#[unsafe(export_name = "reovim_api_retired_scratch_layout")]
pub static RETIRED_SCRATCH_LAYOUT: [usize; 4] = [
    mem::size_of::<AcoSave>(),
    mem::align_of::<AcoSave>(),
    mem::size_of::<super::window::WinExecute>(),
    mem::align_of::<super::window::WinExecute>(),
];
macro_rules! entry {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/buffer.c`.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel(&crate::api::buffer::reovim_api_buffer_host,$($arg),*)}}
}}
entry!("api_buf_ensure_loaded",entry_api_buf_ensure_loaded,ensure_loaded,(id:i32,e:*mut Error)->*mut c_void);
entry!("nvim_buf_line_count",entry_nvim_buf_line_count,count,(id:i32,e:*mut Error)->i64);
entry!("nvim_buf_attach",entry_nvim_buf_attach,attach,(c:u64,id:i32,send:bool,opts:*mut AttachOptions,e:*mut Error)->bool);
entry!("nvim_buf_detach",entry_nvim_buf_detach,detach,(c:u64,id:i32,e:*mut Error)->bool);
entry!("nvim_buf_get_lines",entry_nvim_buf_get_lines,get_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
entry!("nvim_buf_set_lines",entry_nvim_buf_set_lines,set_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:*mut Arena,e:*mut Error)->());
entry!("nvim_buf_set_text",entry_nvim_buf_set_text,set_text,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,replacement:Array,arena:*mut Arena,e:*mut Error)->());
entry!("nvim_buf_get_text",entry_nvim_buf_get_text,get_text,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,opts:*const u8,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
entry!("nvim_buf_get_offset",entry_nvim_buf_get_offset,offset,(id:i32,index:i64,e:*mut Error)->i64);
entry!("nvim_buf_get_var",entry_nvim_buf_get_var,get_var,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Object);
entry!("nvim_buf_get_changedtick",entry_nvim_buf_get_changedtick,tick,(id:i32,e:*mut Error)->i64);
entry!("nvim_buf_get_keymap",entry_nvim_buf_get_keymap,get_keymap,(id:i32,mode:String,arena:*mut Arena,e:*mut Error)->Array);
entry!("nvim_buf_set_keymap",entry_nvim_buf_set_keymap,set_keymap,(c:u64,id:i32,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,e:*mut Error)->());
entry!("nvim_buf_del_keymap",entry_nvim_buf_del_keymap,del_keymap,(c:u64,id:i32,mode:String,lhs:String,e:*mut Error)->());
entry!("nvim_buf_set_var",entry_nvim_buf_set_var,set_var,(id:i32,name:String,value:Object,e:*mut Error)->());
entry!("nvim_buf_del_var",entry_nvim_buf_del_var,del_var,(id:i32,name:String,e:*mut Error)->());
entry!("nvim_buf_get_name",entry_nvim_buf_get_name,name,(id:i32,e:*mut Error)->String);
entry!("nvim_buf_is_loaded",entry_nvim_buf_is_loaded,is_loaded,(id:i32)->bool);
entry!("nvim_buf_delete",entry_nvim_buf_delete,delete,(id:i32,opts:*const DeleteOptions,e:*mut Error)->());
entry!("nvim_buf_is_valid",entry_nvim_buf_is_valid,is_valid,(id:i32)->bool);
entry!("nvim_buf_del_mark",entry_nvim_buf_del_mark,del_mark,(id:i32,name:String,e:*mut Error)->bool);
entry!("nvim_buf_set_mark",entry_nvim_buf_set_mark,set_mark,(id:i32,name:String,line:i64,col:i64,opts:*const u8,e:*mut Error)->bool);
entry!("nvim_buf_get_mark",entry_nvim_buf_get_mark,get_mark,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Array);
entry!("nvim__buf_stats",entry_nvim_buf_stats,stats,(id:i32,arena:*mut Arena,e:*mut Error)->Dict);
entry!("buf_collect_lines",entry_buf_collect_lines,collect,(b:*mut c_void,n:usize,start:i32,idx:i32,replace:bool,a:*mut Array,state:*mut c_void,arena:*mut Arena)->());
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
#[unsafe(export_name = "nvim_buf_set_name")]
pub unsafe extern "C-unwind" fn entry_nvim_buf_set_name(id: i32, name: String, e: *mut Error) {
    let mut scratch = AcoSave(mem::MaybeUninit::uninit());
    unsafe {
        set_name(
            &crate::api::buffer::reovim_api_buffer_host,
            id,
            name,
            e,
            (&raw mut scratch).cast(),
        )
    }
}
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
#[unsafe(export_name = "nvim_buf_call")]
pub unsafe extern "C-unwind" fn entry_nvim_buf_call(id: i32, fun: i32, e: *mut Error) -> Object {
    let mut scratch = AcoSave(mem::MaybeUninit::uninit());
    unsafe {
        call(
            &crate::api::buffer::reovim_api_buffer_host,
            id,
            fun,
            e,
            (&raw mut scratch).cast(),
        )
    }
}
