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

use reovim_state::typed_refs::{
    BufferRef, TabpageRef, WindowRef, buf as buf_fields, tab as tab_fields, win as win_fields,
};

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

impl AttachOptions {
    fn apply_to(&mut self, cb: &mut updates::Callbacks) {
        let slots: [(u64, &mut i32, &mut i32); 5] = [
            (1u64 << 3, &mut self.on_lines, &mut cb.lines),
            (1u64 << 2, &mut self.on_bytes, &mut cb.bytes),
            (1u64 << 7, &mut self.on_changedtick, &mut cb.tick),
            (1u64 << 5, &mut self.on_detach, &mut cb.detach),
            (1u64 << 6, &mut self.on_reload, &mut cb.reload),
        ];
        for (mask, src, dst) in slots {
            if self.present & mask != 0 {
                *dst = *src;
                *src = -2i32;
            }
        }
        cb.utf_sizes = self.utf_sizes;
        cb.preview = self.preview;
    }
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
fn loaded(b: BufferRef) -> bool {
    // SAFETY: `b` is a live buffer reference on the main thread.
    unsafe { !b.read(buf_fields::MEMFILE).is_null() }
}
pub(crate) fn ensure_loaded(id: i32, e: &mut Error) -> Option<BufferRef> {
    // SAFETY: Buffer handle lookup and load check run on the main thread.
    unsafe {
        let b = BufferRef::from_raw(find(id, e))?;
        if !loaded(b) && !window::reovim_buf_ensure_loaded(b.as_ptr()) {
            error(e, b"Failed to load buffer");
            return None;
        }
        Some(b)
    }
}
fn count(id: i32, e: &mut Error) -> i64 {
    // SAFETY: Buffer handle lookup and line-count field read run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return 0;
        };
        if !loaded(b) {
            0
        } else {
            b.read(buf_fields::LINES) as i64
        }
    }
}
fn attach(c: u64, id: i32, send: bool, opts: Option<&mut AttachOptions>, e: &mut Error) -> bool {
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
    if local && let Some(opts) = opts {
        opts.apply_to(&mut cb);
    }
    // SAFETY: Buffer lookup and update registration run on the main thread.
    unsafe {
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
fn detach(c: u64, id: i32, e: &mut Error) -> bool {
    // SAFETY: Buffer lookup and update unregistration run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return false;
        };
        updates::reovim_update_unregister(b.as_ptr(), c);
        true
    }
}
fn init_lines(state: *mut c_void, a: Option<&mut Array>, size: usize, arena: *mut Arena) {
    // SAFETY: Caller supplies either a live Lua state or a live arena and array slot.
    unsafe {
        if !state.is_null() {
            crate::ffi::luajit::lua_createtable(state.cast(), size as i32, 0);
        } else if let Some(a) = a {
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
fn push_replaced_line(state: *mut c_void, src: &[u8], first: usize) {
    let len = src.len();
    if len <= 4096 {
        let mut inline = [0u8; 4096];
        let dst = &mut inline[..len];
        translate_nl_to_nul_into(src, first, dst);
        // SAFETY: `state` is a live Lua state and `dst` is valid for `len` bytes.
        unsafe { crate::ffi::luajit::lua_pushlstring(state.cast(), dst.as_ptr(), len) };
    } else {
        let mut heap = vec![0u8; len];
        translate_nl_to_nul_into(src, first, &mut heap);
        // SAFETY: `state` is a live Lua state and `heap` is valid for `len` bytes.
        unsafe { crate::ffi::luajit::lua_pushlstring(state.cast(), heap.as_ptr(), len) };
    }
}
fn push_line(
    state: *mut c_void,
    a: Option<&mut Array>,
    s: *const u8,
    len: usize,
    idx: i32,
    replace: bool,
    arena: *mut Arena,
) {
    // SAFETY: Caller supplies a live buffer line slice `(s, len)` and either Lua state or arena/array.
    unsafe {
        if !state.is_null() {
            let first = if s.is_null() || !replace || len == 0 {
                len
            } else {
                first_newline_before_nul(core::slice::from_raw_parts(s, len))
            };
            if first < len {
                push_replaced_line(state, core::slice::from_raw_parts(s, len), first);
            } else {
                crate::ffi::luajit::lua_pushlstring(state.cast(), s, len);
            }
            crate::ffi::luajit::lua_rawseti(state.cast(), -2, idx + 1);
        } else if let Some(a) = a {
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
            a.items.add(a.size).write(Object {
                kind: 4,
                data: ApiData { string: text },
            });
            a.size += 1;
        }
    }
}
pub fn collect(
    b: BufferRef,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    mut a: Option<&mut Array>,
    state: *mut c_void,
    arena: *mut Arena,
) {
    let raw_b = b.as_ptr();
    // SAFETY: `b` is a live buffer on the main thread; `a`/`state`/`arena` match caller's destination.
    unsafe {
        if crate::storage::large_file::is_active(raw_b) {
            memline::reovim_ml_flush(raw_b, false);
            if crate::storage::large_file::for_each_line_range(raw_b, start, n, |i, s, len| {
                push_line(
                    state,
                    a.as_deref_mut(),
                    s.cast_mut(),
                    len,
                    idx + i as i32,
                    replace,
                    arena,
                );
            }) {
                return;
            }
        }
        for i in 0..n {
            let line = start + i as i32;
            let s = memline::reovim_ml_get_buf(raw_b, line);
            let len = memline::reovim_ml_get_length(raw_b, line) as usize;
            push_line(
                state,
                a.as_deref_mut(),
                s,
                len,
                idx + i as i32,
                replace,
                arena,
            );
        }
    }
}
#[inline]
pub fn lines_range(
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    e: &mut Error,
) -> Option<(BufferRef, i32, usize)> {
    // SAFETY: Buffer handle lookup and index normalization run on the main thread.
    unsafe {
        let b = BufferRef::from_raw(find(id, e))?;
        if !loaded(b) {
            return None;
        }
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(b.as_ptr(), start, true, &mut oob);
        let end = helpers::reovim_api_normalize_index(b.as_ptr(), end, true, &mut oob);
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
pub(crate) fn get_lines(
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    arena: *mut Arena,
    state: *mut c_void,
    e: &mut Error,
) -> Array {
    let mut out = helpers::empty_array();
    let Some((b, start, size)) = lines_range(id, start, end, strict, e) else {
        return out;
    };
    init_lines(state, Some(&mut out), size, arena);
    collect(
        b,
        size,
        start,
        0,
        c != (1u64 << 63),
        Some(&mut out),
        state,
        arena,
    );
    out
}

fn get_text(
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    _opts: *const u8,
    arena: *mut Arena,
    state: *mut c_void,
    e: &mut Error,
) -> Array {
    let mut out = helpers::empty_array();
    // SAFETY: Buffer lookup, index normalization, and text extraction run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return out;
        };
        if !loaded(b) {
            return out;
        }
        let raw_b = b.as_ptr();
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(raw_b, sr, false, &mut oob);
        let er = helpers::reovim_api_normalize_index(raw_b, er, false, &mut oob);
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
        init_lines(state, Some(&mut out), size, arena);
        if sr == er {
            let line = helpers::reovim_api_buf_get_text(raw_b, sr, sc, ec, e);
            if e.kind != -1 {
                return helpers::empty_array();
            }
            push_line(
                state,
                Some(&mut out),
                line.data,
                line.size,
                0,
                replace,
                arena,
            );
            return out;
        }
        let first = helpers::reovim_api_buf_get_text(
            raw_b,
            sr,
            sc,
            crate::api::helpers::helpers_hf::max_column() - 1,
            e,
        );
        if e.kind != -1 {
            return helpers::empty_array();
        }
        push_line(
            state,
            Some(&mut out),
            first.data,
            first.size,
            0,
            replace,
            arena,
        );
        if size > 2 {
            collect(
                b,
                size - 2,
                sr as i32 + 1,
                1,
                replace,
                Some(&mut out),
                state,
                arena,
            );
        }
        let last = helpers::reovim_api_buf_get_text(raw_b, er, 0, ec, e);
        if e.kind != -1 {
            return helpers::empty_array();
        }
        push_line(
            state,
            Some(&mut out),
            last.data,
            last.size,
            size as i32 - 1,
            replace,
            arena,
        );
        out
    }
}
fn fix_cursor(win: WindowRef, lo: i32, hi: i32, extra: i32) {
    let raw_win = win.as_ptr();
    // SAFETY: `win` is a live window on the main thread.
    unsafe {
        let p = field::<Position>(raw_win, crate::value::window::host::win_cursor());
        if (*p).line >= lo {
            if (*p).line >= hi {
                (*p).line += extra;
            } else if extra < 0 {
                cursor::reovim_check_cursor_lnum(raw_win);
            }
            cursor::reovim_check_cursor_col(raw_win);
            cursor::viewport::reovim_changed_cline_bef_curs(raw_win);
            *win.field(win_fields::VALID) &= !64i32;
            cursor::viewport::scroll::reovim_update_topline(raw_win);
        } else {
            cursor::viewport::reovim_invalidate_botline_win(raw_win);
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

fn fix_position(
    b: BufferRef,
    p: &mut Position,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
    mode: i32,
) {
    adjust_position_for_text_edit(p, sr, sc, er, ec, new_rows, new_cols, mode, |end| {
        // SAFETY: `b` is a live buffer on the main thread.
        unsafe { memline::reovim_ml_get_length(b.as_ptr(), end) }
    });
}
fn fix_columns(win: WindowRef, sr: i32, sc: i32, er: i32, ec: i32, new_rows: i32, new_cols: i32) {
    let raw_win = win.as_ptr();
    // SAFETY: `win` is a live window on the main thread with a valid buffer and cursor slot.
    unsafe {
        let mode = if raw_win == *crate::value::window::host::current_win()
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
        let buf = BufferRef::from_raw_unchecked(win.read(win_fields::BUFFER));
        let cursor_pos = &mut *field::<Position>(raw_win, crate::value::window::host::win_cursor());
        fix_position(buf, cursor_pos, sr, sc, er, ec, new_rows, new_cols, mode);
        cursor::reovim_check_cursor_col(raw_win);
        cursor::viewport::reovim_changed_cline_bef_curs(raw_win);
        cursor::viewport::reovim_invalidate_botline_win(raw_win);
    }
}
fn copy_line(arena: *mut Arena, text: String) -> *mut u8 {
    // SAFETY: Caller supplies a live arena and readable `text` slice.
    unsafe {
        let p = allocation::reovim_arena_memdupz(arena, text.data.cast(), text.size).cast::<u8>();
        crate::text::reovim_text_memsub(p, 0, b'\n' as _, text.size);
        p
    }
}
fn mutate_after_undo<const COUNT_BYTES: bool>(
    b: BufferRef,
    start: i64,
    end: i64,
    lines: &[*mut u8],
    e: &mut Error,
) -> Option<(i32, isize)> {
    let raw_b = b.as_ptr();
    // SAFETY: `b` is a live buffer and every line pointer in `lines` is a live arena string.
    unsafe {
        let new_len = lines.len();
        let old_len = (end - start) as usize;
        let to_delete = old_len.saturating_sub(new_len);
        let mut extra = 0i32;
        for _ in 0..to_delete {
            if memline::reovim_ml_delete_buffer(raw_b, start as i32, false) == 0 {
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
            if memline::reovim_ml_replace_buf(raw_b, n as i32, line, false, true) == 0 {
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
            if memline::reovim_ml_append_buffer(raw_b, n as i32, line, 0, false) == 0 {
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
pub(crate) fn set_lines(
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    replacement: Array,
    arena: *mut Arena,
    e: &mut Error,
) {
    let Some(b) = ensure_loaded(id, e) else {
        return;
    };
    let raw_b = b.as_ptr();
    // SAFETY: `b` is a live loaded buffer on the main thread; `replacement` and `arena` are caller-owned.
    unsafe {
        let mut oob = false;
        let start = helpers::reovim_api_normalize_index(raw_b, start, true, &mut oob);
        let end = helpers::reovim_api_normalize_index(raw_b, end, true, &mut oob);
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
        if b.read(buf_fields::MODIFIABLE) == 0 {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(raw_b, start as i32 - 1, end as i32) == 0 {
            error(e, b"Failed to save undo information");
        } else {
            let deleted = get_region_bytecount(raw_b, start as i32, end as i32, 0, 0);
            if let Some((extra, inserted)) = mutate_after_undo::<true>(b, start, end, line_slice, e)
            {
                value::marks::reovim_mark_adjust_buf(
                    raw_b,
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
                    && raw_b == *crate::value::window::host::current_buf()
                    && (*visual).line >= start as i32
                {
                    if (*visual).line >= end as i32 {
                        (*visual).line += extra;
                    }
                    cursor::reovim_check_visual_pos();
                }
                extmark::extmark_splice(
                    raw_b,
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
                change::views::reovim_change_lines(raw_b, start as i32, 0, end as i32, extra, true);
                let mut tab = TabpageRef::from_raw(*crate::value::window::host::first_tab());
                while let Some(tref) = tab {
                    // The active tab's window list lives in firstwin, not tp_firstwin.
                    let mut win = WindowRef::from_raw(
                        if tref.as_ptr() == *crate::value::window::host::current_tab() {
                            *crate::value::window::host::first_win()
                        } else {
                            tref.read(tab_fields::FIRST)
                        },
                    );
                    while let Some(wref) = win {
                        if wref.read(win_fields::BUFFER) == raw_b {
                            fix_cursor(wref, start as i32, end as i32, extra);
                        }
                        win = WindowRef::from_raw(wref.read(win_fields::NEXT).cast());
                    }
                    tab = TabpageRef::from_raw(tref.read(tab_fields::NEXT).cast());
                }
            }
        }
        helpers::reovim_api_try_leave(&saved, e);
    }
}
fn set_text(
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    mut replacement: Array,
    arena: *mut Arena,
    e: &mut Error,
) {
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
    let Some(b) = ensure_loaded(id, e) else {
        return;
    };
    let raw_b = b.as_ptr();
    // SAFETY: `b` is a live loaded buffer on the main thread; `replacement` and `arena` are caller-owned.
    unsafe {
        let mut oob = false;
        let sr = helpers::reovim_api_normalize_index(raw_b, sr, false, &mut oob);
        if oob {
            range(e, c"start_row");
            return;
        }
        let er = helpers::reovim_api_normalize_index(raw_b, er, false, &mut oob);
        if oob {
            range(e, c"end_row");
            return;
        }
        // Another line lookup can release its cache: copy before the next lookup.
        let text = memline::reovim_ml_get_buf(raw_b, sr as i32);
        let slen = memline::reovim_ml_get_length(raw_b, sr as i32);
        let sc = if sc < 0 { slen as i64 + sc + 1 } else { sc };
        if sc < 0 || sc > slen as i64 {
            range(e, c"start_col");
            return;
        }
        let start = allocation::reovim_arena_memdupz(arena, text.cast(), sc as usize).cast::<u8>();
        let text = memline::reovim_ml_get_buf(raw_b, er as i32);
        let elen = memline::reovim_ml_get_length(raw_b, er as i32);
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
                old_byte += memline::reovim_ml_get_length(raw_b, (sr + i) as i32) as isize + 1;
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
        if n > 1 {
            for (slot, rep) in line_slice[1..n - 1].iter_mut().zip(&rep_items[1..n - 1]) {
                let item = rep.data.string;
                *slot = copy_line(arena, item);
                new_byte += item.size as isize + 1;
            }
            line_slice[n - 1] = last;
            new_byte += last_item.size as isize + 1;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        if b.read(buf_fields::MODIFIABLE) == 0 {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(raw_b, sr as i32 - 1, er as i32 + 1) == 0 {
            error(e, b"Failed to save undo information");
        } else if let Some((extra, _)) = mutate_after_undo::<false>(b, sr, er + 1, line_slice, e) {
            let extent = (ec - if er == sr { sc } else { 0 }) as i32;
            value::marks::reovim_mark_adjust_buf(
                raw_b,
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
                && raw_b == *crate::value::window::host::current_buf()
                && reovim_base::editor_globals::visual_mode() != 22
            {
                let visual = &mut *crate::startup::globals_retired::VIsual
                    .get()
                    .cast::<crate::value::mbyte::Position>();
                fix_position(
                    b,
                    visual,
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
                raw_b,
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
            change::views::reovim_change_lines(
                raw_b,
                sr as i32,
                sc as i32,
                er as i32 + 1,
                extra,
                true,
            );
            let mut tab = TabpageRef::from_raw(*crate::value::window::host::first_tab());
            while let Some(tref) = tab {
                // The active tab's window list lives in firstwin, not tp_firstwin.
                let mut win = WindowRef::from_raw(
                    if tref.as_ptr() == *crate::value::window::host::current_tab() {
                        *crate::value::window::host::first_win()
                    } else {
                        tref.read(tab_fields::FIRST)
                    },
                );
                while let Some(wref) = win {
                    if wref.read(win_fields::BUFFER) == raw_b {
                        let pos = read::<Position>(
                            wref.as_ptr(),
                            crate::value::window::host::win_cursor(),
                        );
                        if pos.line >= sr as i32 && pos.line <= er as i32 {
                            fix_columns(
                                wref,
                                sr as i32,
                                sc as i32,
                                er as i32,
                                ec as i32,
                                n as i32,
                                last_item.size as i32,
                            );
                        } else {
                            fix_cursor(wref, sr as i32, er as i32, extra);
                        }
                    }
                    win = WindowRef::from_raw(wref.read(win_fields::NEXT).cast());
                }
                tab = TabpageRef::from_raw(tref.read(tab_fields::NEXT).cast());
            }
        }
        helpers::reovim_api_try_leave(&saved, e);
    }
}
fn offset(id: i32, index: i64, e: &mut Error) -> i64 {
    // SAFETY: Buffer lookup, line-count check, and memline offset query run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return 0;
        };
        if !loaded(b) {
            return -1;
        }
        if index < 0 || index > b.read(buf_fields::LINES) as i64 {
            invalid(e, b"Index out of bounds");
            return 0;
        }
        memline::reovim_ml_find_offset(b.as_ptr(), index as i32 + 1, ptr::null_mut(), true) as i64
    }
}
/// Non-erroring buffer variable lookup (zero allocations on miss).
pub fn try_get_var(id: i32, name: String, arena: Option<&mut Arena>) -> Option<Object> {
    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    let arena_ptr = arena.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: Buffer lookup and buffer-vars dictionary read run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, &mut err)) else {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return None;
        };
        helpers::try_dict_get_value(b.read(buf_fields::VARS).cast(), name, arena_ptr)
    }
}

fn get_var(id: i32, name: String, arena: *mut Arena, e: &mut Error) -> Object {
    // SAFETY: Buffer lookup and buffer-vars dictionary read run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return helpers::nil();
        };
        helpers::reovim_api_dict_get_value(b.read(buf_fields::VARS).cast(), name, arena, e)
    }
}
fn set_var(id: i32, name: String, value: Object, e: &mut Error) {
    // SAFETY: Buffer lookup and buffer-vars dictionary write run on the main thread.
    unsafe {
        if let Some(b) = BufferRef::from_raw(find(id, e)) {
            helpers::reovim_api_dict_set_var(
                b.read(buf_fields::VARS).cast(),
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
fn del_var(id: i32, name: String, e: &mut Error) {
    // SAFETY: Buffer lookup and buffer-vars dictionary delete run on the main thread.
    unsafe {
        if let Some(b) = BufferRef::from_raw(find(id, e)) {
            helpers::reovim_api_dict_set_var(
                b.read(buf_fields::VARS).cast(),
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
fn tick(id: i32, e: &mut Error) -> i64 {
    // SAFETY: Buffer lookup and changedtick field read run on the main thread.
    unsafe {
        let b = find(id, e);
        if b.is_null() { -1 } else { read(b, 224usize) }
    }
}
fn get_keymap(id: i32, mode: String, arena: *mut Arena, e: &mut Error) -> Array {
    // SAFETY: Buffer lookup and keymap array query run on the main thread.
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_array();
        }
        mapping::reovim_keymap_array(mode, b, arena.cast())
    }
}
fn set_keymap(
    c: u64,
    id: i32,
    mode: String,
    lhs: String,
    rhs: String,
    opts: *mut mapping::KeymapOptions,
    e: &mut Error,
) {
    // SAFETY: Keymap modification runs on the main thread with caller-owned options.
    unsafe { mapping::reovim_modify_keymap(c, id, false, mode, lhs, rhs, opts, e) }
}
fn del_keymap(c: u64, id: i32, mode: String, lhs: String, e: &mut Error) {
    // SAFETY: Keymap deletion runs on the main thread.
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
fn name(id: i32, e: &mut Error) -> String {
    // SAFETY: Buffer lookup and filename field read run on the main thread.
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::empty_string();
        }
        let name = read::<*mut u8>(b, 160usize);
        helpers::reovim_api_cstr_as_string(name)
    }
}
fn set_name(id: i32, name: String, e: &mut Error, scratch: &mut AcoSave) {
    // SAFETY: Buffer lookup, temporary autocmd buffer switch, and rename run on the main thread.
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
        aucmd_prepbuf(ptr::from_mut(scratch).cast(), b);
        let ret = write_commands::reovim_write_rename(name.data);
        aucmd_restbuf(ptr::from_mut(scratch).cast());
        if !is_current {
            *crate::value::window::host::redrawing_disabled() -= 1;
            *crate::value::window::host::acd().cast_mut() = acd;
        }
        helpers::reovim_api_try_leave(&saved, e);
        if e.kind != -1 {
            return;
        }
        if ret == 0 {
            error(e, b"Failed to rename buffer");
        }
    }
}
fn is_loaded(id: i32) -> bool {
    let mut stub = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: Buffer lookup and stub error cleanup run on the main thread.
    unsafe {
        let b = BufferRef::from_raw(find(id, &mut stub));
        helpers::reovim_api_api_clear_error(&mut stub);
        b.is_some_and(loaded)
    }
}
fn is_valid(id: i32) -> bool {
    let mut stub = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: Buffer lookup and stub error cleanup run on the main thread.
    unsafe {
        let b = find(id, &mut stub);
        helpers::reovim_api_api_clear_error(&mut stub);
        !b.is_null()
    }
}
fn delete(id: i32, opts: &DeleteOptions, e: &mut Error) {
    // SAFETY: Buffer lookup and buffer unload/wipeout run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return;
        };
        if e.kind != -1 {
            return;
        }
        let result = window::reovim_do_buffer_ext(
            opts.action(),
            1i32,
            1,
            b.read(buf_fields::NUMBER),
            opts.flags(),
        );
        if result == 0 {
            error(e, b"Failed to unload buffer.");
        }
    }
}
fn mark_name(name: String, e: &mut Error) -> bool {
    if name.size != 1 {
        // SAFETY: `e` is caller-owned and `name.data` is valid per `ApiString` contract.
        unsafe {
            helpers::reovim_api_api_err_invalid(
                e,
                c"mark name (must be a single char)".as_ptr().cast(),
                name.data,
                0,
                true,
            );
        }
        return false;
    }
    true
}
fn find_mark(b: BufferRef, name: String, e: &mut Error) -> *mut value::marks::Mark {
    // SAFETY: `b` is a live buffer on the main thread and `name` has length 1.
    unsafe {
        let mark = value::marks::reovim_mark_get(
            b.as_ptr(),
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
fn del_mark(id: i32, name: String, e: &mut Error) -> bool {
    // SAFETY: Buffer/mark lookups and mark clearing run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return false;
        };
        if !mark_name(name, e) {
            return false;
        }
        let m = find_mark(b, name, e);
        if m.is_null() {
            return false;
        }
        if (*m).position.line != 0 && (*m).number == b.read(buf_fields::NUMBER) {
            helpers::reovim_api_set_mark(b.as_ptr(), name, 0, 0, e)
        } else {
            false
        }
    }
}
fn set_mark(id: i32, name: String, line: i64, col: i64, _opts: *const u8, e: &mut Error) -> bool {
    let Some(b) = ensure_loaded(id, e) else {
        return false;
    };
    if !mark_name(name, e) {
        return false;
    }
    // SAFETY: `b` is a live loaded buffer on the main thread.
    unsafe { helpers::reovim_api_set_mark(b.as_ptr(), name, line, col, e) }
}
fn integer(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
fn get_mark(id: i32, name: String, arena: *mut Arena, e: &mut Error) -> Array {
    // SAFETY: Buffer/mark lookups and arena array allocation run on the main thread.
    unsafe {
        let Some(b) = BufferRef::from_raw(find(id, e)) else {
            return helpers::empty_array();
        };
        if !mark_name(name, e) {
            return helpers::empty_array();
        }
        let m = find_mark(b, name, e);
        if m.is_null() {
            return helpers::empty_array();
        }
        let (line, col) = if (*m).number == b.read(buf_fields::NUMBER) {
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
fn call(id: i32, fun: i32, e: &mut Error, scratch: &mut AcoSave) -> Object {
    // SAFETY: Buffer lookup, temporary autocmd buffer switch, and Lua ref call run on the main thread.
    unsafe {
        let b = find(id, e);
        if b.is_null() {
            return helpers::nil();
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        aucmd_prepbuf(ptr::from_mut(scratch).cast(), b);
        let out = executor::reovim_lua_call_ref(
            fun,
            ptr::null(),
            helpers::empty_array(),
            2,
            ptr::null_mut(),
            ptr::from_mut(e).cast(),
        );
        aucmd_restbuf(ptr::from_mut(scratch).cast());
        helpers::reovim_api_try_leave(&saved, e);
        out
    }
}
fn put(d: &mut Dict, key: &CStr, value: Object) {
    // SAFETY: `d` was arena-allocated with sufficient capacity for every `put` in `stats`.
    unsafe {
        d.items.add(d.size).write(Pair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        d.size += 1;
    }
}
fn stats(id: i32, arena: *mut Arena, e: &mut Error) -> Dict {
    // SAFETY: Buffer lookup, memline/undo field reads, and arena dict allocation run on the main thread.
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
fn legacy_index(i: i64) -> i64 {
    if i < 0 { i.wrapping_sub(1) } else { i }
}
pub(crate) fn legacy_get(id: i32, index: i64, arena: *mut Arena, e: &mut Error) -> String {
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
    if e.kind == -1 && out.size > 0 {
        // SAFETY: `get_lines` initialized `out.items` with `out.size` string `Object`s.
        unsafe { (*out.items).data.string }
    } else {
        helpers::empty_string()
    }
}
pub(crate) fn legacy_set(id: i32, index: i64, line: String, arena: *mut Arena, e: &mut Error) {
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
pub(crate) fn legacy_del(id: i32, index: i64, arena: *mut Arena, e: &mut Error) {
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
macro_rules! entry {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/buffer.c`.
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/buffer.c`.
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/buffer.c` entry-point contract.
            unsafe { $body }
        }
    };
}
macro_rules! entry_export {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/buffer.c`.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/buffer.c` entry-point contract.
            unsafe { $body }
        }
    };
}
entry!("api_buf_ensure_loaded",entry_api_buf_ensure_loaded,(id:i32,e:*mut Error)->*mut c_void,ensure_loaded(id,&mut *e).map_or(ptr::null_mut(),BufferRef::as_ptr));
entry!("nvim_buf_line_count",entry_nvim_buf_line_count,(id:i32,e:*mut Error)->i64,count(id,&mut *e));
entry_export!("nvim_buf_attach",entry_nvim_buf_attach,(c:u64,id:i32,send:bool,opts:*mut AttachOptions,e:*mut Error)->bool,attach(c,id,send,opts.as_mut(),&mut *e));
entry_export!("nvim_buf_detach",entry_nvim_buf_detach,(c:u64,id:i32,e:*mut Error)->bool,detach(c,id,&mut *e));
entry_export!("nvim_buf_get_lines",entry_nvim_buf_get_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array,get_lines(c,id,start,end,strict,arena,state,&mut *e));
entry_export!("nvim_buf_set_lines",entry_nvim_buf_set_lines,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:*mut Arena,e:*mut Error)->(),set_lines(c,id,start,end,strict,replacement,arena,&mut *e));
entry!("nvim_buf_set_text",entry_nvim_buf_set_text,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,replacement:Array,arena:*mut Arena,e:*mut Error)->(),set_text(c,id,sr,sc,er,ec,replacement,arena,&mut *e));
entry!("nvim_buf_get_text",entry_nvim_buf_get_text,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,opts:*const u8,arena:*mut Arena,state:*mut c_void,e:*mut Error)->Array,get_text(c,id,sr,sc,er,ec,opts,arena,state,&mut *e));
entry!("nvim_buf_get_offset",entry_nvim_buf_get_offset,(id:i32,index:i64,e:*mut Error)->i64,offset(id,index,&mut *e));
entry!("nvim_buf_get_var",entry_nvim_buf_get_var,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Object,get_var(id,name,arena,&mut *e));
entry!("nvim_buf_get_changedtick",entry_nvim_buf_get_changedtick,(id:i32,e:*mut Error)->i64,tick(id,&mut *e));
entry!("nvim_buf_get_keymap",entry_nvim_buf_get_keymap,(id:i32,mode:String,arena:*mut Arena,e:*mut Error)->Array,get_keymap(id,mode,arena,&mut *e));
entry!("nvim_buf_set_keymap",entry_nvim_buf_set_keymap,(c:u64,id:i32,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,e:*mut Error)->(),set_keymap(c,id,mode,lhs,rhs,opts,&mut *e));
entry!("nvim_buf_del_keymap",entry_nvim_buf_del_keymap,(c:u64,id:i32,mode:String,lhs:String,e:*mut Error)->(),del_keymap(c,id,mode,lhs,&mut *e));
entry!("nvim_buf_set_var",entry_nvim_buf_set_var,(id:i32,name:String,value:Object,e:*mut Error)->(),set_var(id,name,value,&mut *e));
entry!("nvim_buf_del_var",entry_nvim_buf_del_var,(id:i32,name:String,e:*mut Error)->(),del_var(id,name,&mut *e));
entry!("nvim_buf_get_name",entry_nvim_buf_get_name,(id:i32,e:*mut Error)->String,name(id,&mut *e));
entry!("nvim_buf_is_loaded",entry_nvim_buf_is_loaded,safe,(id:i32)->bool,is_loaded(id));
entry!("nvim_buf_delete",entry_nvim_buf_delete,(id:i32,opts:*const DeleteOptions,e:*mut Error)->(),delete(id,&*opts,&mut *e));
entry!("nvim_buf_is_valid",entry_nvim_buf_is_valid,safe,(id:i32)->bool,is_valid(id));
entry!("nvim_buf_del_mark",entry_nvim_buf_del_mark,(id:i32,name:String,e:*mut Error)->bool,del_mark(id,name,&mut *e));
entry!("nvim_buf_set_mark",entry_nvim_buf_set_mark,(id:i32,name:String,line:i64,col:i64,opts:*const u8,e:*mut Error)->bool,set_mark(id,name,line,col,opts,&mut *e));
entry_export!("nvim_buf_get_mark",entry_nvim_buf_get_mark,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Array,get_mark(id,name,arena,&mut *e));
entry!("nvim__buf_stats",entry_nvim_buf_stats,(id:i32,arena:*mut Arena,e:*mut Error)->Dict,stats(id,arena,&mut *e));
entry!("buf_collect_lines",entry_buf_collect_lines,(b:*mut c_void,n:usize,start:i32,idx:i32,replace:bool,a:*mut Array,state:*mut c_void,arena:*mut Arena)->(),collect(BufferRef::from_raw_unchecked(b),n,start,idx,replace,a.as_mut(),state,arena));
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_buf_set_name(id: i32, name: String, e: *mut Error) {
    let mut scratch = AcoSave::new();
    // SAFETY: `scratch` is stack-owned with `aco_save_T` layout; caller upholds C-unwind ABI.
    unsafe { set_name(id, name, &mut *e, &mut scratch) }
}
/// # Safety
/// Retains the C entry point of the retired `api/buffer.c` (stack `aco_save_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_buf_call(id: i32, fun: i32, e: *mut Error) -> Object {
    let mut scratch = AcoSave::new();
    // SAFETY: `scratch` is stack-owned with `aco_save_T` layout; caller upholds C-unwind ABI.
    unsafe { call(id, fun, &mut *e, &mut scratch) }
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

    #[test]
    fn attach_options_apply_to_moves_present_callbacks_and_resets_slots() {
        let mut opts = super::AttachOptions {
            present: (1u64 << 3) | (1u64 << 5),
            on_lines: 11,
            on_bytes: 22,
            on_changedtick: 33,
            on_detach: 44,
            on_reload: 55,
            utf_sizes: true,
            preview: true,
        };
        let mut cb = crate::storage::updates::Callbacks {
            lines: -2,
            bytes: -2,
            tick: -2,
            detach: -2,
            reload: -2,
            utf_sizes: false,
            preview: false,
            engine: crate::script::ScriptEngine::Lua,
        };
        opts.apply_to(&mut cb);
        assert_eq!(
            (cb.lines, cb.bytes, cb.tick, cb.detach, cb.reload),
            (11, -2, -2, 44, -2)
        );
        assert!(cb.utf_sizes && cb.preview);
        assert_eq!(
            (
                opts.on_lines,
                opts.on_bytes,
                opts.on_changedtick,
                opts.on_detach,
                opts.on_reload
            ),
            (-2, 22, 33, -2, 55)
        );
    }
}
