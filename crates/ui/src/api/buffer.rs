//! Buffer APIs compose storage, undo, marks and notifications in Native order.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::autocmd::context::{aucmd_prepbuf, aucmd_restbuf};
use crate::value::abi_types::{AutoCommandSave, BufferReference};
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
    allocation::Arena,
    command::write_commands,
    cursor,
    decoration::{
        ApiArray as Array, ApiDict as Dict, ApiError as Error, ApiObject as Object,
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
    BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveTabpage, LiveWindow, LiveWindowMut,
    buf as buf_fields, win as win_fields,
};

const ML_NUMBER: FieldOffset<BufferTag, i32> =
    FieldOffset::new(memline::LINES_OFFSET + mem::offset_of!(memline::Lines, number));
const ML_FLAGS: FieldOffset<BufferTag, i32> =
    FieldOffset::new(memline::LINES_OFFSET + mem::offset_of!(memline::Lines, flags));

const fn empty_error() -> Error {
    Error {
        kind: -1,
        message: ptr::null_mut(),
    }
}

const fn empty_autocmd_save() -> AutoCommandSave {
    AutoCommandSave {
        window_index: 0,
        window_handle: 0,
        new_window: 0,
        previous_window: 0,
        buffer: BufferReference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        },
        tab_dir: ptr::null_mut(),
        global_dir: ptr::null_mut(),
        visual: false,
        prompt: 0,
    }
}

fn normalize_col(col: i64, line_len: i32) -> Option<usize> {
    let resolved = if col < 0 {
        i64::from(line_len) + col + 1
    } else {
        col
    };
    if resolved < 0 || resolved > i64::from(line_len) {
        None
    } else {
        Some(resolved as usize)
    }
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
    set_exception as error, set_out_of_range as range, set_validation as invalid,
};
use crate::screen::load as read;

fn for_each_window_for_buf_mut(b: LiveBuffer<'_>, mut f: impl FnMut(&mut LiveWindowMut<'_>)) {
    let curtab_raw = crate::value::window::host::curtab_live().map(LiveTabpage::raw);
    let mut tab_opt = crate::value::window::host::firsttab_live_mut();
    while let Some(mut tab) = tab_opt {
        let is_curtab = curtab_raw.is_some_and(|ct| ct == tab.as_ref().raw());
        {
            let mut win_opt = if is_curtab {
                crate::value::window::host::firstwin_live_mut()
            } else {
                tab.first_win_mut()
            };
            while let Some(mut win) = win_opt {
                if win
                    .as_ref()
                    .buffer()
                    .is_some_and(|wb| wb.raw() == b.raw())
                {
                    f(&mut win);
                }
                win_opt = win.into_next();
            }
        }
        tab_opt = tab.into_next();
    }
}

fn ensure_loaded_live<'a>(id: i32, e: &mut Error) -> Option<LiveBuffer<'a>> {
    let b = helpers::find_buffer_live(id, e)?;
    if !b.is_loaded() {
        // SAFETY: `b` is a live buffer on the main thread.
        let loaded = unsafe { window::reovim_buf_ensure_loaded(b.as_ptr()) };
        if !loaded {
            error(e, b"Failed to load buffer");
            return None;
        }
    }
    Some(b)
}
pub(crate) fn ensure_loaded(id: i32, e: &mut Error) -> Option<BufferRef> {
    ensure_loaded_live(id, e).map(LiveBuffer::raw)
}
fn count(id: i32, e: &mut Error) -> i64 {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return 0;
    };
    if !b.is_loaded() {
        0
    } else {
        b.line_count() as i64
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
    let b = helpers::find_buffer_live(id, e);
    // SAFETY: Update registration and callback cleanup run on the main thread.
    unsafe {
        let attached = b.is_some_and(|buf| {
            updates::reovim_update_register(
                buf.as_ptr(),
                if local { LUA_BUF_ATTACH_CHANNEL } else { c },
                cb,
                send,
            )
        });
        if !attached && local {
            updates::reovim_update_free_callback(cb);
        }
        attached
    }
}
fn detach(c: u64, id: i32, e: &mut Error) -> bool {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return false;
    };
    // SAFETY: `b` is a live buffer on the main thread.
    unsafe { updates::reovim_update_unregister(b.as_ptr(), c) };
    true
}
enum LineSink<'a> {
    Lua(ptr::NonNull<c_void>),
    Array(&'a mut Array),
    Single(&'a mut String),
}

impl<'a> LineSink<'a> {
    fn for_output(state: *mut c_void, out: &'a mut Array) -> Self {
        match ptr::NonNull::new(state) {
            Some(state_ptr) => Self::Lua(state_ptr),
            None => Self::Array(out),
        }
    }
}

fn init_lines(sink: &mut LineSink<'_>, size: usize, arena: *mut Arena) {
    // SAFETY: `LineSink` holds either a live Lua state or an arena-allocated `Array` slot.
    unsafe {
        match sink {
            LineSink::Lua(state) => {
                crate::ffi::luajit::lua_createtable(state.as_ptr().cast(), size as i32, 0);
            }
            LineSink::Array(a) => {
                **a = helpers::arena_array(arena, size);
            }
            LineSink::Single(_) => {}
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

/// Allocates a NUL-terminated memline buffer for `nvim_buf_set_text` from `prefix`,
/// `replacement` (embedded NULs translated to `b'\n'`), and `suffix`.
fn build_set_text_line(prefix: &[u8], replacement: &[u8], suffix: &[u8]) -> Vec<u8> {
    let len = prefix.len() + replacement.len() + suffix.len();
    let mut out = vec![0u8; len + 1];
    assemble_set_text_line(prefix, replacement, suffix, &mut out[..len]);
    out
}

/// Encodes raw line bytes into a NUL-terminated memline buffer, translating embedded
/// NUL bytes to `b'\n'` per Neovim's memline convention.
fn encode_memline_line(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    out.extend(bytes.iter().map(|&b| if b == 0 { b'\n' } else { b }));
    out.push(0);
    out
}

// Keep the replacement-only stack frame out of ordinary line reads.
#[inline(never)]
fn push_replaced_line(state: ptr::NonNull<c_void>, src: &[u8], first: usize) {
    let len = src.len();
    let mut inline = [0u8; 4096];
    let mut heap = Vec::new();
    let dst = if len <= 4096 {
        &mut inline[..len]
    } else {
        heap.resize(len, 0);
        &mut heap[..]
    };
    translate_nl_to_nul_into(src, first, dst);
    // SAFETY: `state` is a live Lua state and `dst` is valid for `len` bytes.
    unsafe { crate::ffi::luajit::lua_pushlstring(state.as_ptr().cast(), dst.as_ptr(), len) };
}

fn push_line(
    sink: &mut LineSink<'_>,
    s: *const u8,
    len: usize,
    idx: i32,
    replace: bool,
    arena: *mut Arena,
) {
    // SAFETY: Caller supplies a live buffer line slice `(s, len)` and valid sink/arena.
    unsafe {
        if let LineSink::Lua(state) = sink {
            let raw_state = state.as_ptr();
            let src = if s.is_null() || len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(s, len)
            };
            let first = if !replace || src.is_empty() {
                len
            } else {
                first_newline_before_nul(src)
            };
            if first < len {
                push_replaced_line(*state, src, first);
            } else {
                crate::ffi::luajit::lua_pushlstring(raw_state.cast(), s, len);
            }
            crate::ffi::luajit::lua_rawseti(raw_state.cast(), -2, idx + 1);
            return;
        }
        let text = if len == 0 {
            helpers::empty_string()
        } else {
            let copied = helpers::arena_string(
                arena,
                String {
                    data: s.cast_mut(),
                    size: len,
                },
            );
            if replace {
                replace_newlines_before_nul(core::slice::from_raw_parts_mut(copied.data, len));
            }
            copied
        };
        match sink {
            LineSink::Array(a) => {
                assert!(!a.items.is_null() && a.size < a.capacity);
                let slot = a.size;
                let slots = core::slice::from_raw_parts_mut(a.items, a.capacity);
                slots[slot] = helpers::string(text);
                a.size = slot + 1;
            }
            LineSink::Single(out) => {
                **out = text;
            }
            LineSink::Lua(_) => unreachable!(),
        }
    }
}

fn collect_into(
    b: BufferRef,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    mut sink: Option<&mut LineSink<'_>>,
    arena: *mut Arena,
) {
    let raw_b = b.as_ptr();
    // SAFETY: `b` is a live buffer on the main thread; `sink`/`arena` match caller's destination.
    unsafe {
        if crate::storage::large_file::is_active(raw_b) {
            memline::reovim_ml_flush(raw_b, false);
            if crate::storage::large_file::for_each_line_range(raw_b, start, n, |i, s, len| {
                if let Some(sink) = sink.as_deref_mut() {
                    push_line(sink, s, len, idx + i as i32, replace, arena);
                }
            }) {
                return;
            }
        }
        for i in 0..n {
            let line = start + i as i32;
            let s = memline::reovim_ml_get_buf(raw_b, line);
            let len = memline::reovim_ml_get_length(raw_b, line) as usize;
            if let Some(sink) = sink.as_deref_mut() {
                push_line(sink, s, len, idx + i as i32, replace, arena);
            }
        }
    }
}

pub fn collect(
    b: BufferRef,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    a: Option<&mut Array>,
    state: *mut c_void,
    arena: *mut Arena,
) {
    let mut sink = if let Some(state_ptr) = ptr::NonNull::new(state) {
        Some(LineSink::Lua(state_ptr))
    } else {
        a.map(LineSink::Array)
    };
    collect_into(b, n, start, idx, replace, sink.as_mut(), arena);
}
#[inline]
pub fn lines_range(
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    e: &mut Error,
) -> Option<(BufferRef, i32, usize)> {
    let b = helpers::find_buffer_live(id, e)?;
    if !b.is_loaded() {
        return None;
    }
    let mut oob = false;
    let start = helpers::normalize(b.raw(), start, true, &mut oob);
    let end = helpers::normalize(b.raw(), end, true, &mut oob);
    if strict && oob {
        invalid(e, b"Index out of bounds");
        return None;
    }
    if start >= end {
        return None;
    }
    Some((b.raw(), start as i32, (end - start) as usize))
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
    let mut sink = LineSink::for_output(state, &mut out);
    init_lines(&mut sink, size, arena);
    collect_into(
        b,
        size,
        start,
        0,
        c != (1u64 << 63),
        Some(&mut sink),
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
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return out;
    };
    if !b.is_loaded() {
        return out;
    }
    let mut oob = false;
    let sr = helpers::normalize(b.raw(), sr, false, &mut oob);
    let er = helpers::normalize(b.raw(), er, false, &mut oob);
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
    let mut sink = LineSink::for_output(state, &mut out);
    init_lines(&mut sink, size, arena);
    if sr == er {
        let line = helpers::text(b.raw(), sr, sc, ec, e);
        if e.kind != -1 {
            return helpers::empty_array();
        }
        push_line(&mut sink, line.data, line.size, 0, replace, arena);
        return out;
    }
    let first = helpers::text(
        b.raw(),
        sr,
        sc,
        crate::api::helpers::helpers_hf::max_column() - 1,
        e,
    );
    if e.kind != -1 {
        return helpers::empty_array();
    }
    push_line(&mut sink, first.data, first.size, 0, replace, arena);
    if size > 2 {
        collect_into(
            b.raw(),
            size - 2,
            sr as i32 + 1,
            1,
            replace,
            Some(&mut sink),
            arena,
        );
    }
    let last = helpers::text(b.raw(), er, 0, ec, e);
    if e.kind != -1 {
        return helpers::empty_array();
    }
    push_line(
        &mut sink,
        last.data,
        last.size,
        size as i32 - 1,
        replace,
        arena,
    );
    out
}
fn fix_cursor(win: &mut LiveWindowMut<'_>, lo: i32, hi: i32, extra: i32) {
    let raw_win = win.as_ptr();
    let mut pos = win.read(win_fields::CURSOR);
    let in_range = pos.line >= lo;
    let check_lnum = in_range && pos.line < hi && extra < 0;
    if in_range {
        if pos.line >= hi {
            pos.line += extra;
            win.write(win_fields::CURSOR, pos);
        }
        let valid = win.read(win_fields::VALID);
        win.write(win_fields::VALID, valid & !64i32);
    }
    // SAFETY: `win` is a live window on the main thread.
    unsafe {
        if in_range {
            if check_lnum {
                cursor::reovim_check_cursor_lnum(raw_win);
            }
            cursor::reovim_check_cursor_col(raw_win);
            cursor::viewport::reovim_changed_cline_bef_curs(raw_win);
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
fn fix_columns(
    win: &mut LiveWindowMut<'_>,
    sr: i32,
    sc: i32,
    er: i32,
    ec: i32,
    new_rows: i32,
    new_cols: i32,
) {
    let Some(buf) = win.as_ref().buffer() else {
        return;
    };
    let raw_win = win.as_ptr();
    let is_curwin =
        crate::value::window::host::curwin_live().is_some_and(|cw| cw.raw() == win.as_ref().raw());
    let mut cursor_pos = win.read(win_fields::CURSOR);
    // SAFETY: `win` is a live window on the main thread; `State` is live on the main thread.
    unsafe {
        let mode = if is_curwin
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
            buf.raw(),
            &mut cursor_pos,
            sr,
            sc,
            er,
            ec,
            new_rows,
            new_cols,
            mode,
        );
        cursor::reovim_check_cursor_col(raw_win);
        cursor::viewport::reovim_changed_cline_bef_curs(raw_win);
        cursor::viewport::reovim_invalidate_botline_win(raw_win);
    }
    win.write(win_fields::CURSOR, cursor_pos);
}
fn mutate_after_undo(
    b: BufferRef,
    start: i64,
    end: i64,
    lines: &[*mut u8],
    e: &mut Error,
) -> Option<i32> {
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
            extra += 1;
        }
        Some(extra)
    }
}
fn with_try<R>(e: &mut Error, f: impl FnOnce(&mut Error) -> R) -> R {
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    let out = f(e);
    helpers::try_leave(&saved, e);
    out
}

fn is_visual_active_on(b: LiveBuffer<'_>, visual_active: bool) -> bool {
    visual_active && crate::value::window::host::curbuf_live().is_some_and(|cb| cb.raw() == b.raw())
}

pub(crate) fn set_lines(
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    replacement: Array,
    _arena: *mut Arena,
    e: &mut Error,
) {
    let Some(b) = ensure_loaded_live(id, e) else {
        return;
    };
    let mut oob = false;
    let start = helpers::normalize(b.raw(), start, true, &mut oob);
    let end = helpers::normalize(b.raw(), end, true, &mut oob);
    if strict && oob {
        invalid(e, b"Index out of bounds");
        return;
    }
    if start > end {
        invalid(e, b"'start' is higher than 'end'");
        return;
    }
    if !helpers::check_strings(replacement, b"replacement string", c != (1u64 << 63), e) {
        return;
    }
    let raw_b = b.as_ptr();
    with_try(e, |e| {
        if b.modifiable() == 0 {
            error(e, b"Buffer is not 'modifiable'");
            return;
        }
        let mut mutated = None;
        let n = replacement.size;
        // SAFETY: `b` is a live loaded buffer on the main thread; `replacement` is caller-owned.
        unsafe {
            let mut encoded_lines = Vec::with_capacity(n);
            let mut line_ptrs = Vec::with_capacity(n);
            let mut inserted = 0isize;
            if n > 0 && !replacement.items.is_null() {
                let rep_items = core::slice::from_raw_parts(replacement.items, n);
                for item in rep_items {
                    let s = item.data.string;
                    let bytes = if s.size == 0 || s.data.is_null() {
                        &[]
                    } else {
                        core::slice::from_raw_parts(s.data, s.size)
                    };
                    encoded_lines.push(encode_memline_line(bytes));
                    inserted += s.size as isize + 1;
                }
                for line in &mut encoded_lines {
                    line_ptrs.push(line.as_mut_ptr());
                }
            }
            if undo::reovim_undo_save(raw_b, start as i32 - 1, end as i32) == 0 {
                error(e, b"Failed to save undo information");
            } else {
                let deleted = get_region_bytecount(raw_b, start as i32, end as i32, 0, 0);
                if let Some(extra) = mutate_after_undo(b.raw(), start, end, &line_ptrs, e) {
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
                    if is_visual_active_on(
                        b,
                        *crate::startup::globals_retired::VIsual_active
                            .get()
                            .cast::<bool>(),
                    ) {
                        let visual = crate::startup::globals_retired::VIsual
                            .get()
                            .cast::<crate::value::mbyte::Position>();
                        if (*visual).line >= start as i32 {
                            if (*visual).line >= end as i32 {
                                (*visual).line += extra;
                            }
                            cursor::reovim_check_visual_pos();
                        }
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
                    change::views::reovim_change_lines(
                        raw_b,
                        start as i32,
                        0,
                        end as i32,
                        extra,
                        true,
                    );
                    mutated = Some(extra);
                }
            }
        }
        if let Some(extra) = mutated {
            for_each_window_for_buf_mut(b, |win| {
                fix_cursor(win, start as i32, end as i32, extra);
            });
        }
    });
}
fn set_text(
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    replacement: Array,
    _arena: *mut Arena,
    e: &mut Error,
) {
    let Some(b) = ensure_loaded_live(id, e) else {
        return;
    };
    let mut oob = false;
    let sr = helpers::normalize(b.raw(), sr, false, &mut oob);
    if oob {
        range(e, c"start_row");
        return;
    }
    let er = helpers::normalize(b.raw(), er, false, &mut oob);
    if oob {
        range(e, c"end_row");
        return;
    }
    let raw_b = b.as_ptr();
    let single_empty = [helpers::string(helpers::empty_string())];
    let mut window_update: Option<(usize, i32, usize, usize, i32)> = None;
    // SAFETY: `b` is a live loaded buffer on the main thread; `replacement` is caller-owned.
    unsafe {
        // Another line lookup can release its cache: copy before the next lookup.
        let text = memline::reovim_ml_get_buf(raw_b, sr as i32);
        let slen = memline::reovim_ml_get_length(raw_b, sr as i32);
        let Some(sc) = normalize_col(sc, slen) else {
            range(e, c"start_col");
            return;
        };
        let start_line = if text.is_null() || slen <= 0 {
            &[]
        } else {
            core::slice::from_raw_parts(text, slen as usize)
        };
        let prefix = start_line.get(..sc).unwrap_or(&[]).to_vec();
        let text = memline::reovim_ml_get_buf(raw_b, er as i32);
        let elen = memline::reovim_ml_get_length(raw_b, er as i32);
        let Some(ec) = normalize_col(ec, elen) else {
            range(e, c"end_col");
            return;
        };
        let end_line = if text.is_null() || elen <= 0 {
            &[]
        } else {
            core::slice::from_raw_parts(text, elen as usize)
        };
        let suffix = end_line.get(ec..).unwrap_or(&[]).to_vec();
        if sr > er || (sr == er && sc > ec) {
            invalid(e, b"'start' is higher than 'end'");
            return;
        }
        if !helpers::check_strings(replacement, b"replacement string", c != (1u64 << 63), e) {
            return;
        }
        let rep_items = if replacement.size == 0 || replacement.items.is_null() {
            &single_empty[..]
        } else {
            core::slice::from_raw_parts(replacement.items, replacement.size)
        };
        let n = rep_items.len();
        let old_byte = if sr == er {
            (ec - sc) as isize
        } else {
            let mut total = (slen as usize - sc) as isize + ec as isize + 1;
            for i in 1..er - sr {
                total += memline::reovim_ml_get_length(raw_b, (sr + i) as i32) as isize + 1;
            }
            total
        };
        let first_item = rep_items[0].data.string;
        let last_item = rep_items[n - 1].data.string;
        let first_rep = if first_item.size == 0 || first_item.data.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(first_item.data, first_item.size)
        };
        let mut owned_lines = Vec::with_capacity(n);
        owned_lines.push(build_set_text_line(
            &prefix,
            first_rep,
            if n == 1 { &suffix } else { &[] },
        ));
        let mut new_byte = first_item.size as isize;
        if n > 1 {
            for rep in &rep_items[1..n - 1] {
                let item = rep.data.string;
                let item_bytes = if item.size == 0 || item.data.is_null() {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(item.data, item.size)
                };
                owned_lines.push(encode_memline_line(item_bytes));
                new_byte += item.size as isize + 1;
            }
            let last_rep = if last_item.size == 0 || last_item.data.is_null() {
                &[][..]
            } else {
                core::slice::from_raw_parts(last_item.data, last_item.size)
            };
            owned_lines.push(build_set_text_line(&[], last_rep, &suffix));
            new_byte += last_item.size as isize + 1;
        }
        let line_ptrs: Vec<*mut u8> = owned_lines.iter_mut().map(Vec::as_mut_ptr).collect();
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
        if b.modifiable() == 0 {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(raw_b, sr as i32 - 1, er as i32 + 1) == 0 {
            error(e, b"Failed to save undo information");
        } else if let Some(extra) = mutate_after_undo(b.raw(), sr, er + 1, &line_ptrs, e) {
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
            if is_visual_active_on(
                b,
                *crate::startup::globals_retired::VIsual_active
                    .get()
                    .cast::<bool>(),
            ) && reovim_base::editor_globals::visual_mode() != 22
            {
                let visual = &mut *crate::startup::globals_retired::VIsual
                    .get()
                    .cast::<crate::value::mbyte::Position>();
                fix_position(
                    b.raw(),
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
            window_update = Some((sc, extra, ec, n, last_item.size as i32));
        }
        if let Some((sc, extra, ec, n, last_cols)) = window_update {
            for_each_window_for_buf_mut(b, |win| {
                let pos = win.read(win_fields::CURSOR);
                if pos.line >= sr as i32 && pos.line <= er as i32 {
                    fix_columns(
                        win,
                        sr as i32,
                        sc as i32,
                        er as i32,
                        ec as i32,
                        n as i32,
                        last_cols,
                    );
                } else {
                    fix_cursor(win, sr as i32, er as i32, extra);
                }
            });
        }
        helpers::try_leave(&saved, e);
    }
}
fn offset(id: i32, index: i64, e: &mut Error) -> i64 {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return 0;
    };
    if !b.is_loaded() {
        return -1;
    }
    if index < 0 || index > b.line_count() as i64 {
        invalid(e, b"Index out of bounds");
        return 0;
    }
    // SAFETY: `b` is a live loaded buffer and `index` is within `0..=line_count`.
    unsafe {
        memline::reovim_ml_find_offset(b.as_ptr(), index as i32 + 1, ptr::null_mut(), true) as i64
    }
}
/// Non-erroring buffer variable lookup (zero allocations on miss).
pub fn try_get_var(id: i32, name: String, arena: Option<&mut Arena>) -> Option<Object> {
    let mut err = empty_error();
    let Some(b) = helpers::find_buffer_live(id, &mut err) else {
        helpers::clear_error_ref(&mut err);
        return None;
    };
    let arena_ptr = arena.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `b` is a live buffer whose `VARS` dict is live on the main thread, and `arena_ptr` is null or caller-owned.
    unsafe { helpers::try_dict_get_value(b.read(buf_fields::VARS).cast(), name, arena_ptr) }
}

fn get_var(id: i32, name: String, arena: *mut Arena, e: &mut Error) -> Object {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::nil();
    };
    // SAFETY: `b` is a live buffer whose `VARS` dict is live on the main thread.
    unsafe { helpers::dict_get(b.read(buf_fields::VARS).cast(), name, arena, e) }
}
fn mutate_var<const DELETE: bool>(id: i32, name: String, value: Object, e: &mut Error) {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return;
    };
    // SAFETY: `b` is a live buffer whose `VARS` dict is live on the main thread.
    unsafe {
        helpers::dict_set(
            b.read(buf_fields::VARS).cast(),
            name,
            value,
            DELETE,
            false,
            ptr::null_mut(),
            e,
        );
    }
}
fn tick(id: i32, e: &mut Error) -> i64 {
    helpers::find_buffer_live(id, e).map_or(-1, LiveBuffer::changedtick)
}
fn get_keymap(id: i32, mode: String, arena: *mut Arena, e: &mut Error) -> Array {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::empty_array();
    };
    // SAFETY: `b` is a live buffer and `arena` is null or valid writable on the main thread.
    unsafe { mapping::reovim_keymap_array(mode, b.as_ptr(), arena.cast()) }
}
fn modify_keymap<const DELETE: bool>(
    c: u64,
    id: i32,
    mode: String,
    lhs: String,
    rhs: String,
    opts: *mut mapping::KeymapOptions,
    e: &mut Error,
) {
    // SAFETY: Keymap modification runs on the main thread with caller-owned options.
    unsafe { mapping::reovim_modify_keymap(c, id, DELETE, mode, lhs, rhs, opts, e) }
}
fn name(id: i32, e: &mut Error) -> String {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::empty_string();
    };
    let ptr = b.read(buf_fields::FULL_NAME);
    if ptr.is_null() {
        helpers::empty_string()
    } else {
        String {
            data: ptr,
            size: b.read_cstr_bytes(buf_fields::FULL_NAME).len(),
        }
    }
}
fn set_name(id: i32, name: String, e: &mut Error) {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return;
    };
    let mut scratch = empty_autocmd_save();
    let is_current =
        crate::value::window::host::curbuf_live().is_some_and(|cb| cb.raw() == b.raw());
    let ret = with_try(e, |_e| {
        // SAFETY: Temporary autocmd buffer switch, `acd`/`redrawing_disabled` state, and rename run on the main thread.
        unsafe {
            let acd = *crate::value::window::host::acd();
            if !is_current {
                *crate::value::window::host::redrawing_disabled() += 1;
                *crate::value::window::host::acd().cast_mut() = 0;
            }
            aucmd_prepbuf(&mut scratch, b.as_ptr());
            let ret = write_commands::reovim_write_rename(name.data);
            aucmd_restbuf(&mut scratch);
            if !is_current {
                *crate::value::window::host::redrawing_disabled() -= 1;
                *crate::value::window::host::acd().cast_mut() = acd;
            }
            ret
        }
    });
    if e.kind != -1 {
        return;
    }
    if ret == 0 {
        error(e, b"Failed to rename buffer");
    }
}
fn is_loaded(id: i32) -> bool {
    let mut stub = empty_error();
    let b = helpers::find_buffer_live(id, &mut stub);
    helpers::clear_error_ref(&mut stub);
    b.is_some_and(LiveBuffer::is_loaded)
}
fn is_valid(id: i32) -> bool {
    let mut stub = empty_error();
    let b = helpers::find_buffer_live(id, &mut stub);
    helpers::clear_error_ref(&mut stub);
    b.is_some()
}
fn delete(id: i32, opts: &DeleteOptions, e: &mut Error) {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return;
    };
    if e.kind != -1 {
        return;
    }
    let result = {
        // SAFETY: `b` is a live buffer on the main thread.
        unsafe { window::reovim_do_buffer_ext(opts.action(), 1i32, 1, b.number(), opts.flags()) }
    };
    if result == 0 {
        error(e, b"Failed to unload buffer.");
    }
}
fn mark_name(name_bytes: Option<&[u8]>, e: &mut Error) -> Option<u8> {
    match name_bytes {
        Some(&[ch]) => Some(ch),
        other => {
            helpers::invalid_cstr(
                e,
                c"mark name (must be a single char)",
                other.map(helpers::truncate_at_nul),
                0,
                true,
            );
            None
        }
    }
}
fn find_mark(
    b: BufferRef,
    mark_char: u8,
    err_bytes: Option<&[u8]>,
    e: &mut Error,
) -> Option<value::marks::Mark> {
    let curwin =
        crate::value::window::host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
    // SAFETY: `b` is a live buffer on the main thread.
    let mark = unsafe {
        let mark = value::marks::reovim_mark_get(
            b.as_ptr(),
            curwin,
            ptr::null_mut(),
            2i32,
            i32::from(mark_char),
        );
        (!mark.is_null()).then(|| *mark)
    };
    if mark.is_none() {
        helpers::invalid_cstr(
            e,
            c"mark name",
            err_bytes.map(helpers::truncate_at_nul),
            0,
            true,
        );
    }
    mark
}
fn del_mark(id: i32, name: String, name_bytes: Option<&[u8]>, e: &mut Error) -> bool {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return false;
    };
    let Some(mark_char) = mark_name(name_bytes, e) else {
        return false;
    };
    let Some(m) = find_mark(b.raw(), mark_char, name_bytes, e) else {
        return false;
    };
    if m.position.line != 0 && m.number == b.number() {
        helpers::mark(Some(b.raw()), name, 0, 0, e)
    } else {
        false
    }
}
fn set_mark(
    id: i32,
    name: String,
    name_bytes: Option<&[u8]>,
    line: i64,
    col: i64,
    _opts: *const u8,
    e: &mut Error,
) -> bool {
    let Some(b) = ensure_loaded_live(id, e) else {
        return false;
    };
    if mark_name(name_bytes, e).is_none() {
        return false;
    }
    helpers::mark(Some(b.raw()), name, line, col, e)
}
fn get_mark(id: i32, name_bytes: Option<&[u8]>, arena: *mut Arena, e: &mut Error) -> Array {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::empty_array();
    };
    let Some(mark_char) = mark_name(name_bytes, e) else {
        return helpers::empty_array();
    };
    let Some(m) = find_mark(b.raw(), mark_char, name_bytes, e) else {
        return helpers::empty_array();
    };
    let (line, col) = if m.number == b.number() {
        (m.position.line, m.position.col)
    } else {
        (0, 0)
    };
    let items = [
        helpers::integer(line as i64),
        helpers::integer(col as i64),
    ];
    // SAFETY: `arena` is null or valid writable on the main thread.
    unsafe { helpers::arena_array_from_slice(arena, &items) }
}
struct BufCallGuard {
    scratch: AutoCommandSave,
    saved: helpers::TryState,
    restored: bool,
}
impl BufCallGuard {
    fn enter(b: LiveBuffer<'_>) -> Self {
        let mut guard = Self {
            scratch: empty_autocmd_save(),
            saved: helpers::TryState::default(),
            restored: false,
        };
        helpers::try_enter(&mut guard.saved);
        // SAFETY: `guard.scratch` is a valid `AutoCommandSave` and `b` is a live buffer on the main thread.
        unsafe { aucmd_prepbuf(&mut guard.scratch, b.as_ptr()) };
        guard
    }
    fn restore(&mut self, err: &mut Error) {
        // SAFETY: `self.scratch` was initialized by `aucmd_prepbuf` in `enter`.
        unsafe { aucmd_restbuf(&mut self.scratch) };
        helpers::try_leave(&self.saved, err);
    }
    fn finish(mut self, err: &mut Error) {
        self.restored = true;
        self.restore(err);
    }
}
impl Drop for BufCallGuard {
    fn drop(&mut self) {
        if !self.restored {
            let mut ignore_err = empty_error();
            self.restore(&mut ignore_err);
            helpers::clear_error_ref(&mut ignore_err);
        }
    }
}
fn call(id: i32, fun: i32, e: &mut Error) -> Object {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::nil();
    };
    let guard = BufCallGuard::enter(b);
    // SAFETY: `b` is active via `BufCallGuard` and `fun` is a live Lua ref on the main thread.
    let out = unsafe {
        executor::reovim_lua_call_ref(
            fun,
            ptr::null(),
            helpers::empty_array(),
            2,
            ptr::null_mut(),
            ptr::from_mut(e).cast(),
        )
    };
    guard.finish(e);
    out
}
fn put(d: &mut Dict, key: &CStr, value: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    let idx = d.size;
    // SAFETY: `d.items` is non-null with capacity `d.capacity > d.size` checked above.
    let slots = unsafe { core::slice::from_raw_parts_mut(d.items, d.capacity) };
    slots[idx] = Pair {
        key: String {
            data: key.as_ptr().cast_mut().cast(),
            size: key.to_bytes().len(),
        },
        value,
    };
    d.size = idx + 1;
}
fn stats(id: i32, arena: *mut Arena, e: &mut Error) -> Dict {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::empty_dict();
    };
    let flush_count = b.read(buf_fields::FLUSH_COUNT);
    let current_lnum = b.read(ML_NUMBER);
    let line_dirty = b.read(ML_FLAGS) & 2i32 != 0;
    let dirty_bytes = b.read(buf_fields::DELETED_BYTES);
    let dirty_bytes2 = b.read(buf_fields::DELETED_BYTES2);
    let virt_blocks = b.read(buf_fields::MARKTREE_META_ROOT)[0];
    let old = b.read(buf_fields::U_CURHEAD);
    let u = if old.is_null() {
        b.read(buf_fields::U_NEWHEAD)
    } else {
        old
    };
    // SAFETY: `u` (when non-null) is a live undo header on the main thread and `arena` is null or valid writable.
    unsafe {
        let mut out = helpers::reovim_api_arena_dict(arena, 7);
        put(&mut out, c"flush_count", helpers::integer(flush_count as i64));
        put(&mut out, c"current_lnum", helpers::integer(current_lnum as i64));
        put(&mut out, c"line_dirty", helpers::boolean(line_dirty));
        put(&mut out, c"dirty_bytes", helpers::integer(dirty_bytes as i64));
        put(&mut out, c"dirty_bytes2", helpers::integer(dirty_bytes2 as i64));
        put(&mut out, c"virt_blocks", helpers::integer(virt_blocks as i64));
        if !u.is_null() {
            put(
                &mut out,
                c"uhp_extmark_size",
                helpers::integer(read::<usize>(u, 1120usize) as i64),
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
    let Some((b, start, size)) = lines_range(id, index, index.wrapping_add(1), true, e) else {
        return helpers::empty_string();
    };
    let mut out = helpers::empty_string();
    let mut sink = LineSink::Single(&mut out);
    collect_into(b, size, start, 0, true, Some(&mut sink), arena);
    out
}
pub(crate) fn legacy_set(id: i32, index: i64, line: String, arena: *mut Arena, e: &mut Error) {
    let mut object = helpers::string(line);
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
entry!("nvim_buf_set_keymap",entry_nvim_buf_set_keymap,(c:u64,id:i32,mode:String,lhs:String,rhs:String,opts:*mut mapping::KeymapOptions,e:*mut Error)->(),modify_keymap::<false>(c,id,mode,lhs,rhs,opts,&mut *e));
entry!("nvim_buf_del_keymap",entry_nvim_buf_del_keymap,(c:u64,id:i32,mode:String,lhs:String,e:*mut Error)->(),modify_keymap::<true>(c,id,mode,lhs,String{data:c"".as_ptr().cast_mut().cast(),size:0},ptr::null_mut(),&mut *e));
entry!("nvim_buf_set_var",entry_nvim_buf_set_var,(id:i32,name:String,value:Object,e:*mut Error)->(),mutate_var::<false>(id,name,value,&mut *e));
entry!("nvim_buf_del_var",entry_nvim_buf_del_var,(id:i32,name:String,e:*mut Error)->(),mutate_var::<true>(id,name,helpers::nil(),&mut *e));
entry!("nvim_buf_get_name",entry_nvim_buf_get_name,(id:i32,e:*mut Error)->String,name(id,&mut *e));
entry!("nvim_buf_is_loaded",entry_nvim_buf_is_loaded,safe,(id:i32)->bool,is_loaded(id));
entry!("nvim_buf_delete",entry_nvim_buf_delete,(id:i32,opts:*const DeleteOptions,e:*mut Error)->(),delete(id,&*opts,&mut *e));
entry!("nvim_buf_is_valid",entry_nvim_buf_is_valid,safe,(id:i32)->bool,is_valid(id));
entry!("nvim_buf_del_mark",entry_nvim_buf_del_mark,(id:i32,name:String,e:*mut Error)->bool,{
    let name_bytes = (!name.data.is_null()).then(|| {
        if name.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(name.data, name.size)
        }
    });
    del_mark(id,name,name_bytes,&mut *e)
});
entry!("nvim_buf_set_mark",entry_nvim_buf_set_mark,(id:i32,name:String,line:i64,col:i64,opts:*const u8,e:*mut Error)->bool,{
    let name_bytes = (!name.data.is_null()).then(|| {
        if name.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(name.data, name.size)
        }
    });
    set_mark(id,name,name_bytes,line,col,opts,&mut *e)
});
entry_export!("nvim_buf_get_mark",entry_nvim_buf_get_mark,(id:i32,name:String,arena:*mut Arena,e:*mut Error)->Array,{
    let name_bytes = (!name.data.is_null()).then(|| {
        if name.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(name.data, name.size)
        }
    });
    get_mark(id,name_bytes,arena,&mut *e)
});
entry!("nvim__buf_stats",entry_nvim_buf_stats,(id:i32,arena:*mut Arena,e:*mut Error)->Dict,stats(id,arena,&mut *e));
entry!("buf_collect_lines",entry_buf_collect_lines,(b:*mut c_void,n:usize,start:i32,idx:i32,replace:bool,a:*mut Array,state:*mut c_void,arena:*mut Arena)->(),collect(BufferRef::from_raw_unchecked(b),n,start,idx,replace,a.as_mut(),state,arena));
entry!("nvim_buf_set_name",entry_nvim_buf_set_name,(id:i32,name:String,e:*mut Error)->(),set_name(id,name,&mut *e));
entry!("nvim_buf_call",entry_nvim_buf_call,(id:i32,fun:i32,e:*mut Error)->Object,call(id,fun,&mut *e));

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
    let mut err = empty_error();
    let Some(b) = helpers::find_buffer_live(buf, &mut err) else {
        return Err(api_error_message(&mut err));
    };

    let guard = BufCallGuard::enter(b);

    let result = f();

    guard.finish(&mut err);

    match result {
        Ok(val) => {
            if err.kind != -1 {
                Err(api_error_message(&mut err))
            } else {
                Ok(val)
            }
        }
        Err(e) => {
            helpers::clear_error_ref(&mut err);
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

    #[test]
    fn normalize_col_and_legacy_index_are_pure_safe_rust() {
        assert_eq!(super::normalize_col(0, 5), Some(0));
        assert_eq!(super::normalize_col(5, 5), Some(5));
        assert_eq!(super::normalize_col(-1, 5), Some(5));
        assert_eq!(super::normalize_col(-6, 5), Some(0));
        assert_eq!(super::normalize_col(-7, 5), None);
        assert_eq!(super::normalize_col(6, 5), None);

        assert_eq!(super::legacy_index(0), 0);
        assert_eq!(super::legacy_index(3), 3);
        assert_eq!(super::legacy_index(-1), -2);
        assert_eq!(super::legacy_index(i64::MIN), i64::MAX);
    }

    #[test]
    fn encode_memline_line_and_build_set_text_line_are_pure_safe_rust() {
        assert_eq!(super::encode_memline_line(b""), b"\0");
        assert_eq!(super::encode_memline_line(b"a\0b\nc"), b"a\nb\nc\0");

        assert_eq!(
            super::build_set_text_line(b"pre", b"x\0y", b"suf"),
            b"prex\nysuf\0"
        );
        assert_eq!(super::build_set_text_line(b"", b"", b""), b"\0");
    }

    #[test]
    fn mark_name_validates_single_byte_and_formats_invalid_error() {
        let mut err = super::empty_error();
        assert_eq!(super::mark_name(Some(b"a"), &mut err), Some(b'a'));
        assert_eq!(err.kind, -1);

        assert_eq!(super::mark_name(Some(b"ab\0cd"), &mut err), None);
        assert_eq!(err.kind, 1);
        super::helpers::clear_error_ref(&mut err);

        assert_eq!(super::mark_name(None, &mut err), None);
        assert_eq!(err.kind, 1);
        super::helpers::clear_error_ref(&mut err);
    }
}
