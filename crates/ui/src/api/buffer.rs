//! Buffer APIs compose storage, undo, marks and notifications in Native order.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::autocmd::retired::{aucmd_prepbuf, aucmd_restbuf};
/// Pure Safe Rust equivalent of `strchr(s, '\n')` bounded by `bytes.len()`:
/// returns the index of the first `b'\n'` before any `0` byte, or `bytes.len()` if none.
fn first_newline_before_nul(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| matches!(b, 0 | b'\n'))
        .filter(|&i| bytes[i] == b'\n')
        .unwrap_or(bytes.len())
}

/// Pure Safe Rust replacement of `b'\n'` with `0` up to the first pre-existing `0` byte.
fn replace_newlines_before_nul(bytes: &mut [u8]) {
    for byte in bytes {
        if *byte == 0 {
            break;
        }
        if *byte == b'\n' {
            *byte = 0;
        }
    }
}
use crate::value::operators::retired::get_region_bytecount;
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
    storage::{change, memline, undo, updates},
    upcalls as executor,
    value::{
        self,
        mbyte::Position,
        window::{self},
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
const LUA_BUF_ATTACH_CHANNEL: u64 = (1 << 63) + 1;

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

impl DeleteOptions {
    const ACTION_WIPEOUT: i32 = 4;
    const ACTION_UNLOAD: i32 = 2;

    fn action(&self) -> i32 {
        if self.unload {
            Self::ACTION_UNLOAD
        } else {
            Self::ACTION_WIPEOUT
        }
    }

    fn flags(&self) -> i32 {
        if self.force {
            crate::value::window::FORCE_BUFFER_FLAG
        } else {
            0
        }
    }
}
use super::helpers::{
    reovim_api_find_buffer_by_handle as find, set_exception as error, set_out_of_range as range,
    set_validation as invalid,
};
use crate::screen::{field, load as read};
unsafe fn loaded(b: *mut c_void) -> bool {
    unsafe {
        !reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::MEMFILE)
            .is_null()
    }
}
unsafe fn ensure_loaded(id: i32, e: *mut Error) -> *mut c_void {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return b;
        }
        if !loaded(b) && !window::reovim_buf_ensure_loaded(b) {
            error(e, b"Failed to load buffer");
            return ptr::null_mut();
        }
        b
    }
}
unsafe fn count(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let b = find(id, e);
        if b.is_null() || !loaded(b) {
            0
        } else {
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::LINES) as i64
        }
    }
}
unsafe fn attach(c: u64, id: i32, send: bool, opts: *mut AttachOptions, e: *mut Error) -> bool {
    unsafe {
        let engine = crate::script::ScriptEngine::Lua;
        let local = c == LUA_BUF_ATTACH_CHANNEL;
        let mut cb = updates::Callbacks {
            lines: -2i32,
            bytes: -2i32,
            tick: -2i32,
            detach: -2i32,
            reload: -2i32,
            utf_sizes: false,
            preview: false,
            engine,
        };
        if local {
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
                if (*opts).present & [1u64 << 3, 1 << 2, 1 << 7, 1 << 5, 1 << 6][i] != 0 {
                    *dest[i] = *refs[i];
                    *refs[i] = -2i32;
                }
            }
            cb.utf_sizes = (*opts).utf_sizes;
            cb.preview = (*opts).preview;
        }
        let b = find(id, e);
        let attached = !b.is_null()
            && updates::reovim_update_register(
                b,
                if local { LUA_BUF_ATTACH_CHANNEL } else { c },
                cb,
                send,
            );
        if !attached && local {
            updates::reovim_update_free_callback(cb);
        }
        attached
    }
}
unsafe fn detach(c: u64, id: i32, e: *mut Error) -> bool {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return false;
        }
        updates::reovim_update_unregister(b, c);
        true
    }
}
unsafe fn init_lines(state: *mut c_void, a: *mut Array, size: usize, arena: *mut Arena) {
    unsafe {
        if !state.is_null() {
            crate::ffi::luajit::lua_createtable(state.cast(), size as i32, 0);
        } else {
            *a = helpers::reovim_api_arena_array(arena, size);
        }
    }
}
/// Pure Safe Rust translator for `push_replaced_line`: copies `src` into `dst`, replacing `'\n'`
/// with `'\0'` up to the first existing NUL byte while preserving any bytes after that NUL.
fn translate_nl_to_nul_into(src: &[u8], first: usize, dst: &mut [u8]) {
    debug_assert_eq!(src.len(), dst.len());
    debug_assert!(first < src.len());
    if first == src.len() - 1 {
        dst.copy_from_slice(src);
        dst[first] = 0;
    } else {
        let prefix = src.iter().position(|&b| b == 0).unwrap_or(src.len());
        dst[..first].copy_from_slice(&src[..first]);
        for (d, &b) in dst[first..prefix].iter_mut().zip(&src[first..prefix]) {
            *d = if b == b'\n' { 0 } else { b };
        }
        dst[prefix..].copy_from_slice(&src[prefix..]);
    }
}

/// Pure Safe Rust line assembler for `nvim_buf_set_text`: concatenates `prefix`, `replacement`
/// (translating embedded NUL bytes to `'\n'` per Neovim memline encoding), and `suffix` into `dst`.
fn assemble_set_text_line(prefix: &[u8], replacement: &[u8], suffix: &[u8], dst: &mut [u8]) {
    debug_assert_eq!(dst.len(), prefix.len() + replacement.len() + suffix.len());
    let mid = prefix.len();
    let tail = mid + replacement.len();
    dst[..mid].copy_from_slice(prefix);
    for (d, &b) in dst[mid..tail].iter_mut().zip(replacement) {
        *d = if b == 0 { b'\n' } else { b };
    }
    dst[tail..].copy_from_slice(suffix);
}

// Keep the replacement-only stack frame out of ordinary line reads.
#[inline(never)]
unsafe fn push_replaced_line(state: *mut c_void, s: *const u8, len: usize, first: usize) {
    // SAFETY: Caller guarantees `s` is readable for `len` bytes, `first < len`, and `state` is live.
    unsafe {
        let src = core::slice::from_raw_parts(s, len);
        if len <= 4096 {
            let mut inline = [0u8; 4096];
            let dst = &mut inline[..len];
            translate_nl_to_nul_into(src, first, dst);
            crate::ffi::luajit::lua_pushlstring(state.cast(), dst.as_ptr(), len);
        } else {
            let mut heap = vec![0u8; len];
            translate_nl_to_nul_into(src, first, &mut heap);
            crate::ffi::luajit::lua_pushlstring(state.cast(), heap.as_ptr(), len);
        }
    }
}
unsafe fn push_line(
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
            } else {
                first_newline_before_nul(core::slice::from_raw_parts(s, len))
            };
            if first < len {
                push_replaced_line(state, s, len, first);
            } else {
                crate::ffi::luajit::lua_pushlstring(state.cast(), s, len);
            }
            crate::ffi::luajit::lua_rawseti(state.cast(), -2, idx + 1);
        } else {
            let mut text = helpers::empty_string();
            if len > 0 {
                text = helpers::reovim_api_arena_string(
                    arena,
                    String {
                        data: s.cast_mut(),
                        size: len,
                    },
                );
                if replace {
                    replace_newlines_before_nul(core::slice::from_raw_parts_mut(text.data, len));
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
pub unsafe fn collect(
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
        if crate::storage::large_file::is_active(b) {
            memline::reovim_ml_flush(b, false);
            if crate::storage::large_file::for_each_line_range(b, start, n, |i, s, len| {
                push_line(state, a, s.cast_mut(), len, idx + i as i32, replace, arena);
            }) {
                return;
            }
        }
        for i in 0..n {
            let line = start + i as i32;
            let s = memline::reovim_ml_get_buf(b, line);
            let len = memline::reovim_ml_get_length(b, line) as usize;
            push_line(state, a, s, len, idx + i as i32, replace, arena);
        }
    }
}
#[inline]
pub unsafe fn lines_range(
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    e: *mut Error,
) -> Option<(*mut c_void, i32, usize)> {
    // SAFETY: the caller owns the API error slot and runs on the editor thread.
    unsafe {
        let b = find(id, e);
        if b.is_null() || !loaded(b) {
            return None;
        }
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(b, start, true, &mut oob);
        let end = helpers::reovim_api_normalize_index(b, end, true, &mut oob);
        if strict && oob {
            invalid(e, b"Index out of bounds");
            return None;
        }
        if start >= end {
            return None;
        }
        Some((b, start as i32, (end - start) as usize))
    }
}
unsafe fn get_lines(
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
        let Some((b, start, size)) = lines_range(id, start, end, strict, e) else {
            return out;
        };
        init_lines(state, &mut out, size, arena);
        collect(b, size, start, 0, c != (1u64 << 63), &mut out, state, arena);
        out
    }
}

unsafe fn get_text(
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
        let b = find(id, e);
        if b.is_null() || !loaded(b) {
            return out;
        }
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(b, sr, false, &mut oob);
        let er = helpers::reovim_api_normalize_index(b, er, false, &mut oob);
        if oob {
            invalid(e, b"Index out of bounds");
            return out;
        }
        if sr > er {
            invalid(e, b"'start' is higher than 'end'");
            return out;
        }
        let size = (er - sr + 1) as usize;
        let replace = c != (1u64 << 63);
        init_lines(state, &mut out, size, arena);
        if sr == er {
            let line = helpers::reovim_api_buf_get_text(b, sr, sc, ec, e);
            if (*e).kind != -1 {
                return helpers::empty_array();
            }
            push_line(state, &mut out, line.data, line.size, 0, replace, arena);
            return out;
        }
        let first = helpers::reovim_api_buf_get_text(
            b,
            sr,
            sc,
            crate::api::helpers::helpers_hf::max_column() - 1,
            e,
        );
        if (*e).kind != -1 {
            return helpers::empty_array();
        }
        push_line(state, &mut out, first.data, first.size, 0, replace, arena);
        if size > 2 {
            collect(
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
        let last = helpers::reovim_api_buf_get_text(b, er, 0, ec, e);
        if (*e).kind != -1 {
            return helpers::empty_array();
        }
        push_line(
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
unsafe fn fix_cursor(win: *mut c_void, lo: i32, hi: i32, extra: i32) {
    unsafe {
        let p = field::<Position>(win, crate::value::window::host::win_cursor());
        if (*p).line >= lo {
            if (*p).line >= hi {
                (*p).line += extra;
            } else if extra < 0 {
                cursor::reovim_check_cursor_lnum(win);
            }
            cursor::reovim_check_cursor_col(win);
            cursor::viewport::reovim_changed_cline_bef_curs(win);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::VALID) &= !64i32;
            cursor::viewport::scroll::reovim_update_topline(win);
        } else {
            cursor::viewport::reovim_invalidate_botline_win(win);
        }
    }
}
fn adjust_position_for_text_edit(
    pos: &mut Position,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
    mode: i32,
    line_len: impl FnOnce(i32) -> i32,
) {
    if pos.line < sr {
        return;
    }
    let old_rows = er - sr + 1;
    let shift = new_rows - old_rows;
    if pos.line > er {
        pos.line += shift;
        return;
    }
    let change_start = if new_rows == 1 { sc } else { 0 };
    let change_end = change_start + new_cols;
    if pos.line == er && pos.col + mode > ec {
        pos.line += shift;
        pos.col += change_end - ec;
        return;
    }
    let old = pos.extra;
    pos.col += pos.extra;
    pos.extra = 0;
    let end = sr + new_rows - 1;
    if pos.line > end {
        pos.line = end;
        let len = line_len(end);
        if pos.col < len {
            pos.col = len;
        }
    }
    if pos.line == end && pos.col > change_end && old == 0 {
        pos.col = change_end;
        if pos.col - mode >= change_start {
            pos.col -= mode;
        }
    }
}

unsafe fn fix_position(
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
    // SAFETY: Caller guarantees `b` is a live buffer and `p` is a writable `Position`.
    unsafe {
        adjust_position_for_text_edit(&mut *p, sr, sc, er, ec, new_rows, new_cols, mode, |end| {
            memline::reovim_ml_get_length(b, end)
        });
    }
}
unsafe fn fix_columns(
    win: *mut c_void,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
) {
    unsafe {
        let mode = if win == *crate::value::window::host::current_win()
            && *crate::startup::globals_retired::State
                .get()
                .cast_const()
                .cast::<i32>()
                & 16i32
                != 0
        {
            0
        } else {
            1
        };
        fix_position(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast(),
            field(win, crate::value::window::host::win_cursor()),
            sr,
            sc,
            er,
            ec,
            new_rows,
            new_cols,
            mode,
        );
        cursor::reovim_check_cursor_col(win);
        cursor::viewport::reovim_changed_cline_bef_curs(win);
        cursor::viewport::reovim_invalidate_botline_win(win);
    }
}
unsafe fn copy_line(arena: *mut Arena, text: String) -> *mut u8 {
    unsafe {
        let p = allocation::reovim_arena_memdupz(arena, text.data.cast(), text.size).cast::<u8>();
        crate::text::reovim_text_memsub(p, 0, b'\n' as _, text.size);
        p
    }
}
unsafe fn mutate_after_undo<const COUNT_BYTES: bool>(
    b: *mut c_void,
    start: i64,
    end: i64,
    lines: &[*mut u8],
    e: *mut Error,
) -> Option<(i32, isize)> {
    // SAFETY: Caller guarantees `b`, `e`, and every line pointer in `lines` are live arena strings.
    unsafe {
        let new_len = lines.len();
        let old_len = (end - start) as usize;
        let to_delete = old_len.saturating_sub(new_len);
        let mut extra = 0i32;
        for _ in 0..to_delete {
            if memline::reovim_ml_delete_buffer(b, start as i32, false) == 0 {
                error(e, b"Failed to delete line");
                return None;
            }
        }
        extra -= to_delete as i32;
        let replace = old_len.min(new_len);
        let mut bytes = 0isize;
        for (i, &line) in lines[..replace].iter().enumerate() {
            let n = start + i as i64;
            if n >= crate::api::helpers::helpers_hf::max_line() {
                invalid(e, b"Index out of bounds");
                return None;
            }
            if memline::reovim_ml_replace_buf(b, n as i32, line, false, true) == 0 {
                error(e, b"Failed to replace line");
                return None;
            }
            if COUNT_BYTES {
                bytes += helpers::bytes(line).len() as isize + 1;
            }
        }
        for (offset, &line) in lines[replace..].iter().enumerate() {
            let i = replace + offset;
            let n = start + i as i64 - 1;
            if n >= crate::api::helpers::helpers_hf::max_line() {
                invalid(e, b"Index out of bounds");
                return None;
            }
            if memline::reovim_ml_append_buffer(b, n as i32, line, 0, false) == 0 {
                error(e, b"Failed to insert line");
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
        let b = ensure_loaded(id, e);
        if b.is_null() {
            return;
        }
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(b, start, true, &mut oob);
        let end = helpers::reovim_api_normalize_index(b, end, true, &mut oob);
        if strict && oob {
            invalid(e, b"Index out of bounds");
            return;
        }
        if start > end {
            invalid(e, b"'start' is higher than 'end'");
            return;
        }
        if !helpers::reovim_api_check_string_array(
            replacement,
            c"replacement string".as_ptr().cast(),
            c != (1u64 << 63),
            e,
        ) {
            return;
        }
        let n = replacement.size;
        let line_slice: &mut [*mut u8] = if n == 0 {
            &mut []
        } else {
            let lines = allocation::reovim_arena_alloc(arena, n * mem::size_of::<*mut u8>(), true)
                .cast::<*mut u8>();
            let rep_items = core::slice::from_raw_parts(replacement.items, n);
            let slots = core::slice::from_raw_parts_mut(lines, n);
            for (slot, item) in slots.iter_mut().zip(rep_items) {
                *slot = copy_line(arena, item.data.string);
            }
            slots
        };
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        // get_region_bytecount follows modifiable and undo checks in the Native flow.
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::MODIFIABLE)
            == 0
        {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(b, start as i32 - 1, end as i32) == 0 {
            error(e, b"Failed to save undo information");
        } else {
            let deleted = get_region_bytecount(b, start as i32, end as i32, 0, 0);
            if let Some((extra, inserted)) = mutate_after_undo::<true>(b, start, end, line_slice, e)
            {
                value::marks::reovim_mark_adjust_buf(
                    b,
                    start as i32,
                    end as i32 - 1,
                    if end > start {
                        crate::api::helpers::helpers_hf::max_line() as i32
                    } else {
                        0
                    },
                    extra,
                    true,
                    1i32,
                    0i32,
                );
                let visual = crate::startup::globals_retired::VIsual
                    .get()
                    .cast::<crate::value::mbyte::Position>();
                if *crate::startup::globals_retired::VIsual_active
                    .get()
                    .cast_const()
                    .cast::<bool>()
                    && b == *crate::value::window::host::current_buf()
                    && (*visual).line >= start as i32
                {
                    if (*visual).line >= end as i32 {
                        (*visual).line += extra;
                    }
                    cursor::reovim_check_visual_pos();
                }
                extmark::extmark_splice(
                    b,
                    start as i32 - 1,
                    0,
                    (end - start) as i32,
                    0,
                    deleted as isize,
                    n as i32,
                    0,
                    inserted,
                    1i32,
                );
                change::views::reovim_change_lines(b, start as i32, 0, end as i32, extra, true);
                let mut tab = *crate::value::window::host::first_tab();
                while !tab.is_null() {
                    // The active tab's window list lives in firstwin, not tp_firstwin.
                    let mut win = if tab == *crate::value::window::host::current_tab() {
                        *crate::value::window::host::first_win()
                    } else {
                        reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                            .read(reovim_state::typed_refs::tab::FIRST)
                    };
                    while !win.is_null() {
                        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::BUFFER)
                            == b
                        {
                            fix_cursor(win, start as i32, end as i32, extra);
                        }
                        win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::NEXT)
                            .cast();
                    }
                    tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                        .read(reovim_state::typed_refs::tab::NEXT)
                        .cast();
                }
            }
        }
        helpers::reovim_api_try_leave(&saved, e);
    }
}
unsafe fn set_text(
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
        let b = ensure_loaded(id, e);
        if b.is_null() {
            return;
        }
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(b, sr, false, &mut oob);
        if oob {
            range(e, c"start_row");
            return;
        }
        let er = helpers::reovim_api_normalize_index(b, er, false, &mut oob);
        if oob {
            range(e, c"end_row");
            return;
        }
        // Another line lookup can release its cache: copy before the next lookup.
        let text = memline::reovim_ml_get_buf(b, sr as i32);
        let slen = memline::reovim_ml_get_length(b, sr as i32);
        let sc = if sc < 0 { slen as i64 + sc + 1 } else { sc };
        if sc < 0 || sc > slen as i64 {
            range(e, c"start_col");
            return;
        }
        let start = allocation::reovim_arena_memdupz(arena, text.cast(), sc as usize).cast::<u8>();
        let text = memline::reovim_ml_get_buf(b, er as i32);
        let elen = memline::reovim_ml_get_length(b, er as i32);
        let ec = if ec < 0 { elen as i64 + ec + 1 } else { ec };
        if ec < 0 || ec > elen as i64 {
            range(e, c"end_col");
            return;
        }
        let end = allocation::reovim_arena_memdupz(
            arena,
            text.add(ec as usize).cast(),
            (elen as i64 - ec) as usize,
        )
        .cast::<u8>();
        if sr > er || (sr == er && sc > ec) {
            invalid(e, b"'start' is higher than 'end'");
            return;
        }
        if !helpers::reovim_api_check_string_array(
            replacement,
            c"replacement string".as_ptr().cast(),
            c != (1u64 << 63),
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
                old_byte += memline::reovim_ml_get_length(b, (sr + i) as i32) as isize + 1;
            }
            old_byte += ec as isize + 1;
        }
        let rep_items = core::slice::from_raw_parts(replacement.items, n);
        let first_item = rep_items[0].data.string;
        let last_item = rep_items[n - 1].data.string;
        let tail = (elen as i64 - ec) as usize;
        let prefix_slice = if sc > 0 {
            core::slice::from_raw_parts(start, sc as usize)
        } else {
            &[][..]
        };
        let first_rep = if first_item.size > 0 {
            core::slice::from_raw_parts(first_item.data, first_item.size)
        } else {
            &[][..]
        };
        let tail_slice = if tail > 0 {
            core::slice::from_raw_parts(end, tail)
        } else {
            &[][..]
        };
        let firstlen =
            prefix_slice.len() + first_rep.len() + if n == 1 { tail_slice.len() } else { 0 };
        let first = allocation::reovim_arena_allocz(arena, firstlen);
        assemble_set_text_line(
            prefix_slice,
            first_rep,
            if n == 1 { tail_slice } else { &[] },
            core::slice::from_raw_parts_mut(first, firstlen),
        );
        let mut last = ptr::null_mut();
        if n > 1 {
            let last_rep = if last_item.size > 0 {
                core::slice::from_raw_parts(last_item.data, last_item.size)
            } else {
                &[][..]
            };
            let lastlen = last_rep.len() + tail_slice.len();
            last = allocation::reovim_arena_allocz(arena, lastlen);
            assemble_set_text_line(
                &[],
                last_rep,
                tail_slice,
                core::slice::from_raw_parts_mut(last, lastlen),
            );
        }
        let lines = allocation::reovim_arena_alloc(arena, n * mem::size_of::<*mut u8>(), true)
            .cast::<*mut u8>();
        let line_slice = core::slice::from_raw_parts_mut(lines, n);
        line_slice[0] = first;
        let mut new_byte = first_item.size as isize;
        if n > 2 {
            for (slot, rep) in line_slice[1..n - 1].iter_mut().zip(&rep_items[1..n - 1]) {
                let item = rep.data.string;
                *slot = copy_line(arena, item);
                new_byte += item.size as isize + 1;
            }
        }
        if n > 1 {
            line_slice[n - 1] = last;
            new_byte += last_item.size as isize + 1;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::MODIFIABLE)
            == 0
        {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(b, sr as i32 - 1, er as i32 + 1) == 0 {
            error(e, b"Failed to save undo information");
        } else if let Some((extra, _)) = mutate_after_undo::<false>(b, sr, er + 1, line_slice, e) {
            let extent = (ec - if er == sr { sc } else { 0 }) as i32;
            value::marks::reovim_mark_adjust_buf(
                b,
                sr as i32,
                er as i32 - 1,
                crate::api::helpers::helpers_hf::max_line() as i32,
                extra,
                true,
                1i32,
                0i32,
            );
            if *crate::startup::globals_retired::VIsual_active
                .get()
                .cast_const()
                .cast::<bool>()
                && b == *crate::value::window::host::current_buf()
                && reovim_base::editor_globals::visual_mode() != 22
            {
                fix_position(
                    b,
                    crate::startup::globals_retired::VIsual
                        .get()
                        .cast::<crate::value::mbyte::Position>(),
                    sr as i32,
                    sc as i32,
                    er as i32,
                    ec as i32,
                    n as i32,
                    last_item.size as i32,
                    1,
                );
                cursor::reovim_check_visual_pos();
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
                1i32,
            );
            change::views::reovim_change_lines(b, sr as i32, sc as i32, er as i32 + 1, extra, true);
            let mut tab = *crate::value::window::host::first_tab();
            while !tab.is_null() {
                // The active tab's window list lives in firstwin, not tp_firstwin.
                let mut win = if tab == *crate::value::window::host::current_tab() {
                    *crate::value::window::host::first_win()
                } else {
                    reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                        .read(reovim_state::typed_refs::tab::FIRST)
                };
                while !win.is_null() {
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BUFFER)
                        == b
                    {
                        let pos = read::<Position>(win, crate::value::window::host::win_cursor());
                        if pos.line >= sr as i32 && pos.line <= er as i32 {
                            fix_columns(
                                win,
                                sr as i32,
                                sc as i32,
                                er as i32,
                                ec as i32,
                                n as i32,
                                last_item.size as i32,
                            );
                        } else {
                            fix_cursor(win, sr as i32, er as i32, extra);
                        }
                    }
                    win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::NEXT)
                        .cast();
                }
                tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .read(reovim_state::typed_refs::tab::NEXT)
                    .cast();
            }
        }
        helpers::reovim_api_try_leave(&saved, e);
    }
}
unsafe fn offset(id: i32, index: i64, e: *mut Error) -> i64 {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return 0;
        }
        if !loaded(b) {
            return -1;
        }
        if index < 0
            || index
                > reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::LINES) as i64
        {
            invalid(e, b"Index out of bounds");
            return 0;
        }
        memline::reovim_ml_find_offset(b, index as i32 + 1, ptr::null_mut(), true) as i64
    }
}
/// Non-erroring buffer variable lookup (zero allocations on miss).
///
/// # Safety
/// Runs on the main editor thread; `name` is a live `ApiString` and `arena` is caller-owned.
pub unsafe fn try_get_var(id: i32, name: String, arena: *mut Arena) -> Option<Object> {
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = find(id, &mut err);
        if b.is_null() {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return None;
        }
        helpers::try_dict_get_value(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::VARS)
                .cast(),
            name,
            arena,
        )
    }
}

unsafe fn get_var(id: i32, name: String, arena: *mut Arena, e: *mut Error) -> Object {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::nil();
        }
        helpers::reovim_api_dict_get_value(
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::VARS)
                .cast(),
            name,
            arena,
            e,
        )
    }
}
unsafe fn set_var(id: i32, name: String, value: Object, e: *mut Error) {
    unsafe {
        let b = find(id, e);
        if !b.is_null() {
            helpers::reovim_api_dict_set_var(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::VARS)
                    .cast(),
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
unsafe fn del_var(id: i32, name: String, e: *mut Error) {
    unsafe {
        let b = find(id, e);
        if !b.is_null() {
            helpers::reovim_api_dict_set_var(
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::VARS)
                    .cast(),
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
unsafe fn tick(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let b = find(id, e);
        if b.is_null() { -1 } else { read(b, 224usize) }
    }
}
unsafe fn get_keymap(id: i32, mode: String, arena: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_array();
        }
        mapping::reovim_keymap_array(mode, b, arena.cast())
    }
}
unsafe fn set_keymap(
    c: u64,
    id: i32,
    mode: String,
    lhs: String,
    rhs: String,
    opts: *mut mapping::KeymapOptions,
    e: *mut Error,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { mapping::reovim_modify_keymap(c, id, false, mode, lhs, rhs, opts, e) }
}
unsafe fn del_keymap(c: u64, id: i32, mode: String, lhs: String, e: *mut Error) {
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
        )
    }
}
unsafe fn name(id: i32, e: *mut Error) -> String {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_string();
        }
        let name = read::<*mut u8>(b, 160usize);
        helpers::reovim_api_cstr_as_string(name)
    }
}
unsafe fn set_name(id: i32, name: String, e: *mut Error, scratch: *mut c_void) {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        let is_current = b == *crate::value::window::host::current_buf();
        let acd = *crate::value::window::host::acd();
        if !is_current {
            *crate::value::window::host::redrawing_disabled() += 1;
            *crate::value::window::host::acd().cast_mut() = 0;
        }
        aucmd_prepbuf(scratch.cast(), b);
        let ret = write_commands::reovim_write_rename(name.data);
        aucmd_restbuf(scratch.cast());
        if !is_current {
            *crate::value::window::host::redrawing_disabled() -= 1;
            *crate::value::window::host::acd().cast_mut() = acd;
        }
        helpers::reovim_api_try_leave(&saved, e);
        if (*e).kind != -1 {
            return;
        }
        if ret == 0 {
            error(e, b"Failed to rename buffer");
        }
    }
}
unsafe fn is_loaded(id: i32) -> bool {
    unsafe {
        let mut stub = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = find(id, &mut stub);
        helpers::reovim_api_api_clear_error(&mut stub);
        !b.is_null() && loaded(b)
    }
}
unsafe fn is_valid(id: i32) -> bool {
    unsafe {
        let mut stub = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let b = find(id, &mut stub);
        helpers::reovim_api_api_clear_error(&mut stub);
        !b.is_null()
    }
}
unsafe fn delete(id: i32, opts: *const DeleteOptions, e: *mut Error) {
    unsafe {
        let b = find(id, e);
        if (*e).kind != -1 {
            return;
        }
        let opts = &*opts;
        let result = window::reovim_do_buffer_ext(
            opts.action(),
            1i32,
            1,
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::NUMBER),
            opts.flags(),
        );
        if result == 0 {
            error(e, b"Failed to unload buffer.");
        }
    }
}
unsafe fn mark_name(name: String, e: *mut Error) -> bool {
    unsafe {
        if name.size != 1 {
            helpers::reovim_api_api_err_invalid(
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
unsafe fn find_mark(b: *mut c_void, name: String, e: *mut Error) -> *mut value::marks::Mark {
    unsafe {
        let mark = value::marks::reovim_mark_get(
            b,
            *crate::value::window::host::current_win(),
            ptr::null_mut(),
            2i32,
            *name.data as i32,
        );
        if mark.is_null() {
            helpers::reovim_api_api_err_invalid(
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
unsafe fn del_mark(id: i32, name: String, e: *mut Error) -> bool {
    unsafe {
        let b = find(id, e);
        if b.is_null() || !mark_name(name, e) {
            return false;
        }
        let m = find_mark(b, name, e);
        if m.is_null() {
            return false;
        }
        if (*m).position.line != 0
            && (*m).number
                == reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::NUMBER)
        {
            helpers::reovim_api_set_mark(b, name, 0, 0, e)
        } else {
            false
        }
    }
}
unsafe fn set_mark(
    id: i32,
    name: String,
    line: i64,
    col: i64,
    _opts: *const u8,
    e: *mut Error,
) -> bool {
    unsafe {
        let b = ensure_loaded(id, e);
        if b.is_null() || !mark_name(name, e) {
            return false;
        }
        helpers::reovim_api_set_mark(b, name, line, col, e)
    }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
unsafe fn get_mark(id: i32, name: String, arena: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let b = find(id, e);
        if b.is_null() || !mark_name(name, e) {
            return helpers::empty_array();
        }
        let m = find_mark(b, name, e);
        if m.is_null() {
            return helpers::empty_array();
        }
        let (line, col) = if (*m).number
            == reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .read(reovim_state::typed_refs::buf::NUMBER)
        {
            ((*m).position.line, (*m).position.col)
        } else {
            (0, 0)
        };
        let mut out = helpers::reovim_api_arena_array(arena, 2);
        let slots = core::slice::from_raw_parts_mut(out.items, 2);
        slots[0] = integer(line as i64);
        slots[1] = integer(col as i64);
        out.size = 2;
        out
    }
}
unsafe fn call(id: i32, fun: i32, e: *mut Error, scratch: *mut c_void) -> Object {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::nil();
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        aucmd_prepbuf(scratch.cast(), b);
        let out = executor::reovim_lua_call_ref(
            fun,
            ptr::null(),
            helpers::empty_array(),
            2,
            ptr::null_mut(),
            e.cast(),
        );
        aucmd_restbuf(scratch.cast());
        helpers::reovim_api_try_leave(&saved, e);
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
unsafe fn stats(id: i32, arena: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_dict();
        }
        let mut out = helpers::reovim_api_arena_dict(arena, 7);
        put(
            &mut out,
            c"flush_count",
            integer(read::<i32>(b, 12744usize) as i64),
        );
        let l = field::<memline::Lines>(b, crate::storage::memline::LINES_OFFSET);
        put(&mut out, c"current_lnum", integer((*l).number as i64));
        put(
            &mut out,
            c"line_dirty",
            Object {
                kind: 1,
                data: ApiData {
                    boolean: (*l).flags & 2i32 != 0,
                },
            },
        );
        put(
            &mut out,
            c"dirty_bytes",
            integer(read::<isize>(b, 12712usize) as i64),
        );
        put(
            &mut out,
            c"dirty_bytes2",
            integer(read::<isize>(b, 12720usize) as i64),
        );
        put(
            &mut out,
            c"virt_blocks",
            integer(crate::storage::change::retired::metadata(b, 1i32) as i64),
        );
        let old = read::<*mut c_void>(b, 7768usize);
        let u = if old.is_null() {
            read::<*mut c_void>(b, 7760usize)
        } else {
            old
        };
        if !u.is_null() {
            put(
                &mut out,
                c"uhp_extmark_size",
                integer(read::<usize>(u, 1120usize) as i64),
            );
        }
        out
    }
}
macro_rules! export {($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Host/arguments retain the original Native API ABI and buffer ownership contract.
 pub(crate) unsafe fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
export!(reovim_api_buffer_ensure_loaded,ensure_loaded,(id:i32,e:*mut Error)->*mut c_void);
export!(reovim_api_buffer_get_lines,get_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
export!(reovim_api_buffer_set_lines,set_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:*mut Arena,e:*mut Error)->());
fn legacy_index(i: i64) -> i64 {
    if i < 0 { i.wrapping_sub(1) } else { i }
}
unsafe fn legacy_get(id: i32, index: i64, arena: *mut Arena, e: *mut Error) -> String {
    unsafe {
        let index = legacy_index(index);
        let out = get_lines(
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
unsafe fn legacy_set(id: i32, index: i64, line: String, arena: *mut Arena, e: *mut Error) {
    unsafe {
        let mut object = Object {
            kind: 4,
            data: ApiData { string: line },
        };
        let index = legacy_index(index);
        set_lines(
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
unsafe fn legacy_del(id: i32, index: i64, arena: *mut Arena, e: *mut Error) {
    unsafe {
        let index = legacy_index(index);
        set_lines(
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
/// # Safety
/// Actual Native update service buffers, arrays, Lua state and arena must be live.
pub use collect as reovim_api_buffer_collect_native;

// Retired `api/buffer.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
/// `reovim_api_buffer_host` from the retired `api/buffer.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
/// `sizeof`/`_Alignof` of `aco_save_T` (56/8) rounded to the scratch below.
#[repr(C, align(8))]
pub(crate) struct AcoSave([u8; 56]);

impl AcoSave {
    const fn new() -> Self {
        Self([0u8; 56])
    }
}
/// Scratch layout exported for `tests/api_retired_buffer_verify.py`:
/// `aco_save_T` size/align and `win_execute_T` size/align.
pub static RETIRED_SCRATCH_LAYOUT: [usize; 4] = [
    mem::size_of::<AcoSave>(),
    mem::align_of::<AcoSave>(),
    mem::size_of::<super::window::WinExecute>(),
    mem::align_of::<super::window::WinExecute>(),
];
macro_rules! entry {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/buffer.c`.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
macro_rules! entry_export {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/buffer.c`.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
entry!("api_buf_ensure_loaded",entry_api_buf_ensure_loaded,ensure_loaded,(id:i32,e:*mut Error)->*mut c_void);
entry!("nvim_buf_line_count",entry_nvim_buf_line_count,count,(id:i32,e:*mut Error)->i64);
entry_export!("nvim_buf_attach",entry_nvim_buf_attach,attach,(c:u64,id:i32,send:bool,opts:*mut AttachOptions,e:*mut Error)->bool);
entry_export!("nvim_buf_detach",entry_nvim_buf_detach,detach,(c:u64,id:i32,e:*mut Error)->bool);
entry_export!("nvim_buf_get_lines",entry_nvim_buf_get_lines,get_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array);
entry_export!("nvim_buf_set_lines",entry_nvim_buf_set_lines,set_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:*mut Arena,e:*mut Error)->());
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
entry_export!("nvim_buf_get_mark",entry_nvim_buf_get_mark,get_mark,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Array);
entry!("nvim__buf_stats",entry_nvim_buf_stats,stats,(id:i32,arena:*mut Arena,e:*mut Error)->Dict);
entry!("buf_collect_lines",entry_buf_collect_lines,collect,(b:*mut c_void,n:usize,start:i32,idx:i32,replace:bool,a:*mut Array,state:*mut c_void,arena:*mut Arena)->());
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_buf_set_name(id: i32, name: String, e: *mut Error) {
    let mut scratch = AcoSave::new();
    // SAFETY: `scratch` is stack-owned with `aco_save_T` layout; caller upholds C-unwind ABI.
    unsafe { set_name(id, name, e, (&raw mut scratch).cast()) }
}
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_buf_call(id: i32, fun: i32, e: *mut Error) -> Object {
    let mut scratch = AcoSave::new();
    // SAFETY: `scratch` is stack-owned with `aco_save_T` layout; caller upholds C-unwind ABI.
    unsafe { call(id, fun, e, (&raw mut scratch).cast()) }
}

#[allow(dead_code)]
fn api_error_message(err: &mut Error) -> std::string::String {
    helpers::take_error_message(err, "nvim_buf_call failed")
}

/// Native Rust closure form of `nvim_buf_call(buf, f)` (E-11).
///
/// Switches the current buffer context to `buf`, executes `f`, and restores the
/// previous buffer context on success, error, or panic.
#[allow(dead_code)]
pub fn buf_call<T>(
    buf: i32,
    f: impl FnOnce() -> Result<T, std::string::String>,
) -> Result<T, std::string::String> {
    struct BufCallGuard {
        scratch: AcoSave,
        saved: helpers::TryState,
        restored: bool,
    }
    impl Drop for BufCallGuard {
        fn drop(&mut self) {
            if !self.restored {
                let mut ignore_err = Error {
                    kind: -1,
                    message: ptr::null_mut(),
                };
                // SAFETY: `scratch` and `saved` were initialized before constructing this guard.
                unsafe {
                    aucmd_restbuf((&raw mut self.scratch).cast());
                    helpers::reovim_api_try_leave(&self.saved, &mut ignore_err);
                    if ignore_err.kind != -1 {
                        helpers::api_clear_error(&mut ignore_err);
                    }
                }
            }
        }
    }

    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `find` validates the buffer handle and sets `err` on failure.
    let b = unsafe { find(buf, &mut err) };
    if b.is_null() {
        return Err(api_error_message(&mut err));
    }

    let mut guard = BufCallGuard {
        scratch: AcoSave::new(),
        saved: helpers::TryState::default(),
        restored: false,
    };
    // SAFETY: `saved` and `scratch` are exclusively owned on stack; `b` is a live buffer.
    unsafe {
        helpers::reovim_api_try_enter(&mut guard.saved);
        aucmd_prepbuf((&raw mut guard.scratch).cast(), b);
    }

    let result = f();

    guard.restored = true;
    // SAFETY: Mirrors `call()` restoration order (`aucmd_restbuf` then `reovim_api_try_leave`).
    unsafe {
        aucmd_restbuf((&raw mut guard.scratch).cast());
        helpers::reovim_api_try_leave(&guard.saved, &mut err);
    }

    match result {
        Ok(val) => {
            if err.kind != -1 {
                Err(api_error_message(&mut err))
            } else {
                Ok(val)
            }
        }
        Err(e) => {
            if err.kind != -1 {
                // SAFETY: `err` is caller-owned.
                unsafe { helpers::api_clear_error(&mut err) };
            }
            Err(e)
        }
    }
}

/// Engine-neutral `ScriptFn` form of `nvim_buf_call(buf, fn)` (E-11).
#[allow(dead_code)]
pub fn buf_call_fn(
    buf: i32,
    fun: &crate::script::ScriptFn,
) -> Result<crate::script::Object, std::string::String> {
    buf_call(buf, || fun.call(&[]).map_err(|e| e.message))
}

#[cfg(test)]
mod buffer_newline_safe_tests {
    use super::{
        assemble_set_text_line, first_newline_before_nul, replace_newlines_before_nul,
        translate_nl_to_nul_into,
    };

    #[test]
    fn first_newline_before_nul_stops_at_nul_and_handles_raw_bytes() {
        assert_eq!(first_newline_before_nul(b"abc\ndef"), 3);
        assert_eq!(first_newline_before_nul(b"abc\0\ndef"), 8);
        assert_eq!(first_newline_before_nul(b"\xff\xfe\n"), 2);
        assert_eq!(first_newline_before_nul(b"no-newline"), 10);
    }

    #[test]
    fn replace_newlines_before_nul_stops_at_existing_nul() {
        let mut buf = *b"a\nb\nc\0d\ne";
        replace_newlines_before_nul(&mut buf);
        assert_eq!(&buf, b"a\0b\0c\0d\ne");
    }

    #[test]
    fn translate_nl_to_nul_and_assemble_set_text_line_are_pure_safe_rust() {
        let mut dst = [0xFFu8; 9];
        translate_nl_to_nul_into(b"a\nb\nc\0d\ne", 1, &mut dst);
        assert_eq!(&dst, b"a\0b\0c\0d\ne");

        let mut single = [0xFFu8; 4];
        translate_nl_to_nul_into(b"abc\n", 3, &mut single);
        assert_eq!(&single, b"abc\0");

        let mut line = [0u8; 10];
        assemble_set_text_line(b"pre", b"a\0b\0", b"suf", &mut line);
        assert_eq!(&line, b"prea\nb\nsuf");
    }

    #[test]
    fn adjust_position_for_text_edit_handles_before_after_same_line_and_clamp() {
        use crate::value::mbyte::Position;

        let mut before = Position {
            line: 2,
            col: 5,
            extra: 0,
        };
        super::adjust_position_for_text_edit(&mut before, 4, 0, 5, 3, 1, 2, 1, |_| 10);
        assert_eq!((before.line, before.col), (2, 5));

        let mut after = Position {
            line: 8,
            col: 3,
            extra: 0,
        };
        super::adjust_position_for_text_edit(&mut after, 4, 0, 5, 3, 4, 2, 1, |_| 10);
        assert_eq!((after.line, after.col), (10, 3));

        let mut same_end_after_col = Position {
            line: 5,
            col: 6,
            extra: 0,
        };
        super::adjust_position_for_text_edit(&mut same_end_after_col, 4, 1, 5, 3, 1, 5, 1, |_| 10);
        assert_eq!((same_end_after_col.line, same_end_after_col.col), (4, 9));

        let mut inside_clamped = Position {
            line: 5,
            col: 2,
            extra: 0,
        };
        super::adjust_position_for_text_edit(&mut inside_clamped, 4, 1, 5, 5, 1, 2, 1, |_| 20);
        assert_eq!((inside_clamped.line, inside_clamped.col), (4, 2));
    }

    #[test]
    fn delete_options_and_aco_save_layout() {
        let unload_force = super::DeleteOptions {
            present: 0,
            force: true,
            unload: true,
        };
        assert_eq!(unload_force.action(), 2);
        assert_eq!(
            unload_force.flags(),
            crate::value::window::FORCE_BUFFER_FLAG
        );

        let wipe_noforce = super::DeleteOptions {
            present: 0,
            force: false,
            unload: false,
        };
        assert_eq!(wipe_noforce.action(), 4);
        assert_eq!(wipe_noforce.flags(), 0);

        assert_eq!(super::RETIRED_SCRATCH_LAYOUT, [56, 8, 4160, 8]);
    }
}
