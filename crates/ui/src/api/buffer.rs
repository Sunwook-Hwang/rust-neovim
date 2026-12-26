//! Buffer APIs compose storage, undo, marks and notifications in Native order.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use super::variables::Scope;
use crate::autocmd::context::{aucmd_prepbuf, aucmd_restbuf};
use crate::script::{Call, Keep};
use crate::value::abi_types::AutoCommandSave;
/// Pure Safe Rust equivalent of `strchr(s, '\n')` bounded by `bytes.len()`:
/// returns the index of the first `b'\n'` before any `0` byte, or `bytes.len()` if none.
fn first_newline_before_nul(bytes: &[u8]) -> usize {
    memchr::memchr(b'\n', bytes)
        .filter(|&i| memchr::memchr(0, &bytes[..i]).is_none())
        .unwrap_or(bytes.len())
}

/// Replaces every `from` with `to`. Without a branch for each byte the compiler does many at once.
fn replace_bytes(bytes: &mut [u8], from: u8, to: u8) {
    for byte in bytes {
        *byte = if *byte == from { to } else { *byte };
    }
}

/// Pure Safe Rust replacement of `b'\n'` with `0` up to the first pre-existing `0` byte.
fn replace_newlines_before_nul(bytes: &mut [u8]) {
    let first = first_newline_before_nul(bytes);
    let end = memchr::memchr(0, &bytes[first..]).map_or(bytes.len(), |i| first + i);
    replace_bytes(&mut bytes[first..end], b'\n', 0);
}
use crate::value::operators::get_region_bytecount;
use crate::{
    allocation::Arena,
    command::write_commands,
    cursor,
    decoration::{
        ApiArray as Array, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiString as String,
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
use core::{ffi::c_void, mem, ptr};
const LUA_BUF_ATTACH_CHANNEL: u64 = (1 << 63) + 1;

use crate::extmark::Extent;
use reovim_state::typed_refs::{
    BufferRef, BufferTag, FieldOffset, LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut,
    buf as buf_fields, win as win_fields,
};

const ML_NUMBER: FieldOffset<BufferTag, i32> =
    FieldOffset::new(memline::LINES_OFFSET + mem::offset_of!(memline::Lines, number));

const fn empty_error() -> Error {
    Error {
        kind: -1,
        message: ptr::null_mut(),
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

pub use reovim_state::script::keyset::KeyDict_buf_attach as AttachOptions;
use reovim_state::script::keyset::KeyDict_empty as EmptyOptions;

/// Moves the callbacks of the caller into `cb`: the options do not own them any more.
fn take_callbacks(options: &mut AttachOptions, cb: &mut updates::Callbacks) {
    let slots: [(u64, &mut i32, &mut i32); 5] = [
        (1u64 << 3, &mut options.on_lines, &mut cb.lines),
        (1u64 << 2, &mut options.on_bytes, &mut cb.bytes),
        (1u64 << 7, &mut options.on_changedtick, &mut cb.tick),
        (1u64 << 5, &mut options.on_detach, &mut cb.detach),
        (1u64 << 6, &mut options.on_reload, &mut cb.reload),
    ];
    for (mask, src, dst) in slots {
        if options.present & mask != 0 {
            *dst = *src;
            *src = -2i32;
        }
    }
    cb.utf_sizes = options.utf_sizes;
    cb.preview = options.preview;
}
pub use reovim_state::script::keyset::KeyDict_buf_delete as DeleteOptions;

/// The `:bunload` or `:bwipeout` action that the options ask for.
fn delete_action(options: &DeleteOptions) -> i32 {
    const ACTION_WIPEOUT: i32 = 4;
    const ACTION_UNLOAD: i32 = 2;
    if options.unload {
        ACTION_UNLOAD
    } else {
        ACTION_WIPEOUT
    }
}

fn delete_flags(options: &DeleteOptions) -> i32 {
    if options.force {
        crate::value::window::FORCE_BUFFER_FLAG
    } else {
        0
    }
}

use super::helpers::{
    set_exception as error, set_out_of_range as range, set_validation as invalid,
};
use crate::screen::load as read;

fn for_each_window_for_buf_mut(b: LiveBuffer<'_>, mut f: impl FnMut(&mut LiveWindowMut<'_>)) {
    for mut win in b.windows_mut() {
        f(&mut win);
    }
}

fn ensure_loaded_live<'a>(id: i32, e: &mut Error) -> Option<LiveBuffer<'a>> {
    let b = helpers::find_buffer_live(id, e)?;
    if !b.is_loaded() {
        let loaded = window::buf_ensure_loaded(Some(b));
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
        take_callbacks(opts, &mut cb);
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
/// The table in which a script gets the lines that it asked for.
pub trait LineTable {
    /// Makes the table, with room for `lines` lines.
    fn start(&mut self, lines: usize);
    /// Stores the line of the zero-based `index`.
    fn store(&mut self, index: i32, line: &[u8]);
}

/// The caller has no table: it gets its lines as an array.
pub enum NoTable {}

impl LineTable for NoTable {
    fn start(&mut self, _: usize) {
        match *self {}
    }
    fn store(&mut self, _: i32, _: &[u8]) {
        match *self {}
    }
}

enum LineSink<'a, T> {
    Script(&'a mut T),
    Array(helpers::Slots<Object>),
    Single(&'a mut String),
}

impl<'a, T: LineTable> LineSink<'a, T> {
    /// Room for `size` lines: in the table of the calling script, or an array when there is none.
    fn with_room(script: Option<&'a mut T>, size: usize, arena: Option<&mut Arena>) -> Self {
        let Some(table) = script else {
            return Self::Array(helpers::Slots::objects(arena, size));
        };
        table.start(size);
        Self::Script(table)
    }

    /// The lines of an array sink; the others gave theirs to their owner.
    fn into_array(self) -> Array {
        match self {
            Self::Array(lines) => lines.into_array(),
            Self::Script(_) | Self::Single(_) => helpers::empty_array(),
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
        let prefix = memchr::memchr(0, src).unwrap_or(src.len());
        dst.copy_from_slice(src);
        replace_bytes(&mut dst[first..prefix], b'\n', 0);
    }
}

/// Stores the NULs of new text as `'\n'`, as Neovim's memline keeps them. Text rarely has one.
fn replace_nuls(text: &mut [u8]) {
    if let Some(first) = memchr::memchr(0, text) {
        replace_bytes(&mut text[first..], 0, b'\n');
    }
}
/// The lines an API call puts into a buffer: `texts`, the first one behind `prefix` and the last one
/// before `suffix`, which are parts of old lines.
struct NewLines<'a> {
    texts: &'a [&'a [u8]],
    prefix: &'a [u8],
    suffix: &'a [u8],
}
impl NewLines<'_> {
    /// Writes line `index` with its closing NUL to `line`. A NUL in a text is a `\n` in memory.
    fn write(&self, index: usize, line: &mut Vec<u8>) {
        line.clear();
        if index == 0 {
            line.extend_from_slice(self.prefix);
        }
        let start = line.len();
        line.extend_from_slice(self.texts[index]);
        replace_nuls(&mut line[start..]);
        if index + 1 == self.texts.len() {
            line.extend_from_slice(self.suffix);
        }
        if !(self.prefix.is_empty() && self.suffix.is_empty()) {
            line.truncate(memline::line_text(line).len());
        }
        line.push(0);
    }
}
impl memline::TerminatedLines for NewLines<'_> {
    fn terminated<'b>(&'b self, index: usize, built: &'b mut memline::LineBuffer) -> &'b [u8] {
        let line = built.empty();
        self.write(index, line);
        line
    }
}

// Keep the replacement-only stack frame out of ordinary line reads.
#[inline(never)]
fn with_replaced_line<R>(src: &[u8], first: usize, use_line: impl FnOnce(&[u8]) -> R) -> R {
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
    use_line(dst)
}

fn push_line<T: LineTable>(
    sink: &mut LineSink<'_, T>,
    line: &[u8],
    idx: i32,
    replace: bool,
    arena: Option<&mut Arena>,
) {
    let first = if !replace || line.is_empty() {
        line.len()
    } else {
        first_newline_before_nul(line)
    };
    if let LineSink::Script(table) = sink {
        if first < line.len() {
            with_replaced_line(line, first, |line| table.store(idx, line));
        } else {
            table.store(idx, line);
        }
        return;
    }
    let text = if line.is_empty() {
        helpers::empty_string()
    } else if first < line.len() {
        with_replaced_line(line, first, |line| helpers::arena_bytes(arena, line))
    } else {
        helpers::arena_bytes(arena, line)
    };
    match sink {
        LineSink::Array(lines) => lines.push(helpers::string(text)),
        LineSink::Single(out) => **out = text,
        LineSink::Script(_) => unreachable!(),
    }
}

fn collect_into<T: LineTable>(
    b: BufferRef,
    n: usize,
    start: i32,
    idx: i32,
    replace: bool,
    sink: &mut LineSink<'_, T>,
    mut arena: Option<&mut Arena>,
) {
    let raw_b = b.as_ptr();
    // SAFETY: `b` is a live buffer on the main thread; `sink`/`arena` match caller's destination.
    unsafe {
        let live = b.as_live();
        if crate::storage::large_file::is_active(live) {
            memline::reovim_ml_flush(raw_b, false);
            if crate::storage::large_file::for_each_line_range(raw_b, start, n, |i, s, len| {
                let line = core::slice::from_raw_parts(s, len);
                push_line(sink, line, idx + i as i32, replace, arena.as_deref_mut());
            }) {
                return;
            }
        }
        for i in 0..n {
            memline::with_buf_line_cstr(live, start + i as i32, |line| {
                push_line(
                    sink,
                    &line[..line.len() - 1],
                    idx + i as i32,
                    replace,
                    arena.as_deref_mut(),
                );
            });
        }
    }
}

/// `n` lines of `b` from line `start` on, as strings in `arena`; a line break in a line is a NUL.
pub fn collect(b: LiveBuffer<'_>, n: usize, start: i32, mut arena: Option<&mut Arena>) -> Array {
    let mut sink = LineSink::with_room(None::<&mut NoTable>, n, arena.as_deref_mut());
    collect_into(b.raw(), n, start, 0, true, &mut sink, arena);
    sink.into_array()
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
pub(crate) fn get_lines<T: LineTable>(
    c: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    mut arena: Option<&mut Arena>,
    script: Option<&mut T>,
    e: &mut Error,
) -> Array {
    let Some((b, start, size)) = lines_range(id, start, end, strict, e) else {
        return helpers::empty_array();
    };
    let mut sink = LineSink::with_room(script, size, arena.as_deref_mut());
    collect_into(b, size, start, 0, c != (1u64 << 63), &mut sink, arena);
    sink.into_array()
}

fn get_text<T: LineTable>(
    c: u64,
    id: i32,
    sr: i64,
    sc: i64,
    er: i64,
    ec: i64,
    mut arena: Option<&mut Arena>,
    script: Option<&mut T>,
    e: &mut Error,
) -> Array {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::empty_array();
    };
    if !b.is_loaded() {
        return helpers::empty_array();
    }
    let mut oob = false;
    let sr = helpers::normalize(b.raw(), sr, false, &mut oob);
    let er = helpers::normalize(b.raw(), er, false, &mut oob);
    if oob {
        invalid(e, b"Index out of bounds");
        return helpers::empty_array();
    }
    if sr > er {
        invalid(e, b"'start' is higher than 'end'");
        return helpers::empty_array();
    }
    let size = (er - sr + 1) as usize;
    let replace = c != (1u64 << 63);
    let mut sink = LineSink::with_room(script, size, arena.as_deref_mut());
    if sr == er {
        let line = helpers::text(b.raw(), sr, sc, ec, e);
        if e.kind != -1 {
            return helpers::empty_array();
        }
        push_line(&mut sink, helpers::string_bytes(&line), 0, replace, arena);
        return sink.into_array();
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
    push_line(
        &mut sink,
        helpers::string_bytes(&first),
        0,
        replace,
        arena.as_deref_mut(),
    );
    if size > 2 {
        collect_into(
            b.raw(),
            size - 2,
            sr as i32 + 1,
            1,
            replace,
            &mut sink,
            arena.as_deref_mut(),
        );
    }
    let last = helpers::text(b.raw(), er, 0, ec, e);
    if e.kind != -1 {
        return helpers::empty_array();
    }
    push_line(
        &mut sink,
        helpers::string_bytes(&last),
        size as i32 - 1,
        replace,
        arena,
    );
    sink.into_array()
}
fn fix_cursor(win: &mut LiveWindowMut<'_>, lo: i32, hi: i32, extra: i32) {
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
    if in_range {
        if check_lnum {
            cursor::check_cursor_lnum(win.as_ref());
        }
        cursor::check_cursor_col(win.as_ref());
        cursor::viewport::changed_cline_bef_curs(win.as_ref());
        cursor::viewport::scroll::update_topline(win.as_ref());
    } else {
        cursor::viewport::invalidate_botline_win(win.as_ref());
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
    b: LiveBuffer<'_>,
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
        memline::buf_line_len(b, end)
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
            buf,
            &mut cursor_pos,
            sr,
            sc,
            er,
            ec,
            new_rows,
            new_cols,
            mode,
        );
        // The column check reads the window's cursor: it must already hold the new position.
        win.write(win_fields::CURSOR, cursor_pos);
        cursor::check_cursor_col(win.as_ref());
        cursor::viewport::changed_cline_bef_curs(win.as_ref());
        cursor::viewport::invalidate_botline_win(win.as_ref());
    }
}
fn mutate_after_undo(
    b: BufferRef,
    start: i64,
    end: i64,
    lines: &NewLines<'_>,
    e: &mut Error,
) -> Option<i32> {
    let raw_b = b.as_ptr();
    let mut line = Vec::new();
    // SAFETY: `b` is a live buffer, and memline has copied `line` when a call returns.
    unsafe {
        let new_len = lines.texts.len();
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
        for i in 0..replace {
            let n = start + i as i64;
            if n >= crate::api::helpers::helpers_hf::max_line() {
                invalid(e, b"Index out of bounds");
                return None;
            }
            lines.write(i, &mut line);
            let len = line.len() - 1;
            if memline::reovim_ml_replace(raw_b, n as i32, line.as_mut_ptr(), len, false, true) == 0
            {
                error(e, b"Failed to replace line");
                return None;
            }
        }
        let mut first = replace;
        if new_len > replace + 1
            && let Some(mut buf) = LiveBufferMut::from_raw(raw_b)
        {
            let after = start + replace as i64 - 1;
            let room = crate::api::helpers::helpers_hf::max_line().saturating_sub(after);
            let end = new_len.min(replace + room.max(0) as usize);
            let added = memline::append_lines_at_once(&mut buf, after as i32, lines, replace..end);
            first += added.unwrap_or(0);
            extra += added.unwrap_or(0) as i32;
        }
        for i in first..new_len {
            let n = start + i as i64 - 1;
            if n >= crate::api::helpers::helpers_hf::max_line() {
                invalid(e, b"Index out of bounds");
                return None;
            }
            lines.write(i, &mut line);
            let len = line.len();
            if memline::reovim_ml_append_buffer(raw_b, n as i32, line.as_mut_ptr(), len, false) == 0
            {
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
    _arena: Option<&mut Arena>,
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
            let mut texts = Vec::with_capacity(n);
            texts.extend(helpers::string_contents(helpers::array_items(&replacement)));
            let inserted = texts
                .iter()
                .map(|text| text.len() as isize + 1)
                .sum::<isize>();
            let lines = NewLines {
                texts: &texts,
                prefix: &[],
                suffix: &[],
            };
            if undo::reovim_undo_save(raw_b, start as i32 - 1, end as i32) == 0 {
                error(e, b"Failed to save undo information");
            } else {
                let deleted = get_region_bytecount(b, start as i32, end as i32, 0, 0);
                if let Some(extra) = mutate_after_undo(b.raw(), start, end, &lines, e) {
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
                    if is_visual_active_on(b, reovim_base::editor_globals::visual_active()) {
                        let visual = &reovim_base::editor_globals::VISUAL;
                        if visual.get().line >= start as i32 {
                            if visual.get().line >= end as i32 {
                                visual.update(|p| p.line += extra);
                            }
                            cursor::reovim_check_visual_pos();
                        }
                    }
                    extmark::extmark_splice(
                        &mut LiveBufferMut::from_raw(raw_b).expect("a live buffer"),
                        start as i32 - 1,
                        0,
                        Extent {
                            rows: (end - start) as i32,
                            cols: 0,
                            bytes: deleted as isize,
                        },
                        Extent {
                            rows: n as i32,
                            cols: 0,
                            bytes: inserted,
                        },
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
    _arena: Option<&mut Arena>,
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
    let slen = memline::buf_line_len(b, sr as i32);
    let Some(sc) = normalize_col(sc, slen) else {
        range(e, c"start_col");
        return;
    };
    let prefix = memline::with_buf_line(b, sr as i32, |line| line[..sc].to_vec());
    let Some(ec) = normalize_col(ec, memline::buf_line_len(b, er as i32)) else {
        range(e, c"end_col");
        return;
    };
    let suffix = memline::with_buf_line(b, er as i32, |line| line[ec..].to_vec());
    // SAFETY: `b` is a live loaded buffer on the main thread; `replacement` is caller-owned.
    unsafe {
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
                total += memline::buf_line_len(b, (sr + i) as i32) as isize + 1;
            }
            total
        };
        let texts: Vec<&[u8]> = helpers::string_contents(rep_items).collect();
        let new_byte = texts
            .iter()
            .map(|text| text.len() as isize + 1)
            .sum::<isize>()
            - 1;
        let last_len = texts[n - 1].len() as i32;
        let lines = NewLines {
            texts: &texts,
            prefix: &prefix,
            suffix: &suffix,
        };
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
        if b.modifiable() == 0 {
            error(e, b"Buffer is not 'modifiable'");
        } else if undo::reovim_undo_save(raw_b, sr as i32 - 1, er as i32 + 1) == 0 {
            error(e, b"Failed to save undo information");
        } else if let Some(extra) = mutate_after_undo(b.raw(), sr, er + 1, &lines, e) {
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
            if is_visual_active_on(b, reovim_base::editor_globals::visual_active())
                && reovim_base::editor_globals::visual_mode() != 22
            {
                let mut visual = reovim_base::editor_globals::VISUAL.get();
                fix_position(
                    b,
                    &mut visual,
                    sr as i32,
                    sc as i32,
                    er as i32,
                    ec as i32,
                    n as i32,
                    last_len,
                    1,
                );
                reovim_base::editor_globals::VISUAL.set(visual);
                cursor::reovim_check_visual_pos();
            }
            extmark::extmark_splice(
                &mut LiveBufferMut::from_raw(raw_b).expect("a live buffer"),
                sr as i32 - 1,
                sc as i32,
                Extent {
                    rows: (er - sr) as i32,
                    cols: extent,
                    bytes: old_byte,
                },
                Extent {
                    rows: n as i32 - 1,
                    cols: last_len,
                    bytes: new_byte,
                },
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
            window_update = Some((sc, extra, ec, n, last_len));
        }
        if let Some((sc, extra, ec, n, last_cols)) = window_update {
            for_each_window_for_buf_mut(b, |win| {
                let pos = win.read(win_fields::CURSOR);
                if pos.line >= sr as i32 && pos.line <= er as i32 {
                    fix_columns(
                        win, sr as i32, sc as i32, er as i32, ec as i32, n as i32, last_cols,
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
    i64::from(memline::find_line_or_offset(
        b,
        index as i32 + 1,
        None,
        true,
    ))
}
/// Non-erroring buffer variable lookup (zero allocations on miss).
pub fn try_get_var(id: i32, name: String, arena: Option<&mut Arena>) -> Option<Object> {
    let mut err = helpers::OwnedError::default();
    Scope::Buffer(id).variables(err.slot())?.get(&name, arena)
}

fn get_var(id: i32, name: String, arena: Option<&mut Arena>, e: &mut Error) -> Object {
    Scope::Buffer(id).get(&name, arena, e)
}
fn mutate_var<const DELETE: bool>(id: i32, name: String, value: Object, e: &mut Error) {
    let Some(mut variables) = Scope::Buffer(id).variables(e) else {
        return;
    };
    if DELETE {
        variables.remove(&name, false, None, e);
    } else {
        variables.set(&name, value, false, None, e);
    }
}
fn tick(id: i32, e: &mut Error) -> i64 {
    helpers::find_buffer_live(id, e).map_or(-1, LiveBuffer::changedtick)
}
fn get_keymap(id: i32, mode: String, arena: Option<&mut Arena>, e: &mut Error) -> Array {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::empty_array();
    };
    keymap_array(helpers::string_bytes(&mode), Some(b), arena)
}
/// The descriptions of the mappings of `mode` that `buffer` has, or that all buffers have.
pub(super) fn keymap_array(
    mode: &[u8],
    buffer: Option<LiveBuffer<'_>>,
    mut arena: Option<&mut Arena>,
) -> Array {
    use mapping::MappingField::{Callback, Number, Text};
    let keymaps = mapping::Keymaps::of(mode, buffer);
    let mut described = Vec::with_capacity(keymaps.len());
    for index in 0..keymaps.len() {
        let mut pairs = Vec::with_capacity(20);
        keymaps.describe(index, &mut |key, field| {
            let value = match field {
                Text(text) => Object {
                    kind: 4,
                    data: crate::decoration::ApiData {
                        string: helpers::arena_bytes(arena.as_deref_mut(), text),
                    },
                },
                Number(integer) => Object {
                    kind: 2,
                    data: crate::decoration::ApiData { integer },
                },
                Callback(held) => Object {
                    kind: 7,
                    data: crate::decoration::ApiData {
                        integer: i64::from(crate::upcalls::reovim_lua_copy_ref(held)),
                    },
                },
            };
            pairs.push(helpers::pair(key, value));
        });
        let dict = helpers::arena_dict_of(arena.as_deref_mut(), pairs.len(), &pairs);
        described.push(Object {
            kind: 6,
            data: crate::decoration::ApiData { dict },
        });
    }
    helpers::arena_array_of(arena, &described)
}
/// Maps or, with `unmap`, unmaps the keys in `texts` (mode, left side and right side), for the buffer
/// `id` or for all.
pub(super) fn change_keymap(
    channel: u64,
    id: Option<i32>,
    unmap: bool,
    texts: [&String; 3],
    opts: Option<&mut mapping::KeymapOptions>,
    e: &mut Error,
) {
    let (callback, options) = match opts {
        Some(opts) => (mapping::take_keymap_callback(opts), Some(&*opts)),
        None => (None, None),
    };
    let buffer = helpers::find_buffer_live(id.unwrap_or(0), e);
    let Some(mut b) = buffer.and_then(|b| reovim_base::buffer_store::BufferNumber::of(b).get_mut())
    else {
        return;
    };
    let [mode, lhs, rhs] = texts.map(helpers::string_bytes);
    let options = options.map(|options| (options, helpers::string_bytes(&options.desc)));
    let changed = mapping::modify_keymap(
        channel,
        &mut b,
        id.is_some(),
        unmap,
        mode,
        lhs,
        rhs,
        options,
        callback,
    );
    match changed {
        Ok(()) => {}
        Err(error) if error.is_validation => helpers::set_validation(e, &error.message),
        Err(error) => helpers::set_exception(e, &error.message),
    }
}
fn modify_keymap<const DELETE: bool>(
    c: u64,
    id: i32,
    mode: String,
    lhs: String,
    rhs: String,
    opts: Option<&mut mapping::KeymapOptions>,
    e: &mut Error,
) {
    // Buffer -1 stands for the mappings of all buffers.
    let id = (id != -1).then_some(id);
    change_keymap(c, id, DELETE, [&mode, &lhs, &rhs], opts, e);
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
    let mut scratch = AutoCommandSave::default();
    let is_current =
        crate::value::window::host::curbuf_live().is_some_and(|cb| cb.raw() == b.raw());
    let ret = with_try(e, |_e| {
        // SAFETY: Temporary autocmd buffer switch, `acd`/`redrawing_disabled` state, and rename run on the main thread.
        unsafe {
            let acd = reovim_base::option_values::AUTOCHDIR.get();
            if !is_current {
                reovim_base::editor_globals::adjust_redrawing_disabled(1);
                reovim_base::option_values::AUTOCHDIR.set(false);
            }
            aucmd_prepbuf(&mut scratch, b);
            let ret =
                write_commands::reovim_write_rename(core::ffi::CStr::from_ptr(name.data.cast()));
            aucmd_restbuf(&mut scratch);
            if !is_current {
                reovim_base::editor_globals::adjust_redrawing_disabled(-1);
                reovim_base::option_values::AUTOCHDIR.set(acd);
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
    helpers::clear_error(&mut stub);
    b.is_some_and(LiveBuffer::is_loaded)
}
fn is_valid(id: i32) -> bool {
    let mut stub = empty_error();
    let b = helpers::find_buffer_live(id, &mut stub);
    helpers::clear_error(&mut stub);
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
        window::reovim_do_buffer_ext(delete_action(opts), 1i32, 1, b.number(), delete_flags(opts))
    };
    if result == 0 {
        error(e, b"Failed to unload buffer.");
    }
}
fn mark_name(name_bytes: Option<&[u8]>, e: &mut Error) -> Option<u8> {
    match name_bytes {
        Some(&[ch]) => Some(ch),
        other => {
            helpers::invalid_cstr(e, c"mark name (must be a single char)", other, 0, true);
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
    let curwin = crate::value::window::host::curwin_live().map(LiveWindow::raw);
    let mark = value::marks::reovim_mark_get(b, curwin, 2, i32::from(mark_char));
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
fn get_mark(id: i32, name_bytes: Option<&[u8]>, arena: Option<&mut Arena>, e: &mut Error) -> Array {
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
    let items = [helpers::integer(line as i64), helpers::integer(col as i64)];
    helpers::arena_array_of(arena, &items)
}
/// State of one `nvim_buf_call`. `try_enter` publishes the address of
/// `saved`'s message list, so this lives in the caller's frame and
/// [`BufCallGuard`] only borrows it: the guard may move, the state cannot.
struct BufCallFrame {
    scratch: AutoCommandSave,
    saved: helpers::TryState,
}
impl BufCallFrame {
    fn new() -> Self {
        Self {
            scratch: AutoCommandSave::default(),
            saved: helpers::TryState::default(),
        }
    }
}
struct BufCallGuard<'a> {
    frame: &'a mut BufCallFrame,
    restored: bool,
}
impl<'a> BufCallGuard<'a> {
    fn enter(b: LiveBuffer<'_>, frame: &'a mut BufCallFrame) -> Self {
        helpers::try_enter(&mut frame.saved);
        aucmd_prepbuf(&mut frame.scratch, b);
        Self {
            frame,
            restored: false,
        }
    }
    fn restore(&mut self, err: &mut Error) {
        aucmd_restbuf(&mut self.frame.scratch);
        helpers::try_leave(&self.frame.saved, err);
    }
    fn finish(mut self, err: &mut Error) {
        self.restored = true;
        self.restore(err);
    }
}
impl Drop for BufCallGuard<'_> {
    fn drop(&mut self) {
        if !self.restored {
            let mut ignore_err = empty_error();
            self.restore(&mut ignore_err);
            helpers::clear_error(&mut ignore_err);
        }
    }
}
fn call(id: i32, fun: i32, e: &mut Error) -> Object {
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::nil();
    };
    let mut frame = BufCallFrame::new();
    let guard = BufCallGuard::enter(b, &mut frame);
    let out = Call::new(&[], Keep::Reference).function_in(fun, None, e);
    guard.finish(e);
    out
}
fn stats(id: i32, arena: Option<&mut Arena>, e: &mut Error) -> Dict {
    use crate::storage::{large_file, memline};
    use reovim_base::deleted_text::DeletedText;
    let Some(b) = helpers::find_buffer_live(id, e) else {
        return helpers::empty_dict();
    };
    let flush_count = b.read(buf_fields::FLUSH_COUNT);
    let current_lnum = b.read(ML_NUMBER);
    let line_dirty = b.cached_line_changed();
    let [dirty_bytes, dirty_bytes2] = [DeletedText::Lines, DeletedText::Extmarks].map(|text| {
        let (bytes, uncounted) = memline::deleted_bytes(b, text);
        bytes + large_file::old_sizes(b, uncounted)
    });
    let virt_blocks = b.read(buf_fields::MARKTREE_META_ROOT)[0];
    let old = b.read(buf_fields::U_CURHEAD);
    let u = if old.is_null() {
        b.read(buf_fields::U_NEWHEAD)
    } else {
        old
    };
    let mut pairs = vec![
        helpers::pair(c"flush_count", helpers::integer(flush_count as i64)),
        helpers::pair(c"current_lnum", helpers::integer(current_lnum as i64)),
        helpers::pair(c"line_dirty", helpers::boolean(line_dirty)),
        helpers::pair(c"dirty_bytes", helpers::integer(dirty_bytes as i64)),
        helpers::pair(c"dirty_bytes2", helpers::integer(dirty_bytes2 as i64)),
        helpers::pair(c"virt_blocks", helpers::integer(virt_blocks as i64)),
    ];
    if !u.is_null() {
        // SAFETY: `u` is a live undo header on the main thread.
        let header = unsafe { &*u.cast::<crate::storage::undo::Header>() };
        let extmark_size = header.extmarks.len();
        pairs.push(helpers::pair(
            c"uhp_extmark_size",
            helpers::integer(extmark_size as i64),
        ));
    }
    helpers::arena_dict_of(arena, 7, &pairs)
}
fn legacy_index(i: i64) -> i64 {
    if i < 0 { i.wrapping_sub(1) } else { i }
}
pub(crate) fn legacy_get(id: i32, index: i64, arena: Option<&mut Arena>, e: &mut Error) -> String {
    let index = legacy_index(index);
    let Some((b, start, size)) = lines_range(id, index, index.wrapping_add(1), true, e) else {
        return helpers::empty_string();
    };
    let mut out = helpers::empty_string();
    let mut sink = LineSink::<NoTable>::Single(&mut out);
    collect_into(b, size, start, 0, true, &mut sink, arena);
    out
}
pub(crate) fn legacy_set(
    id: i32,
    index: i64,
    line: String,
    arena: Option<&mut Arena>,
    e: &mut Error,
) {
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
pub(crate) fn legacy_del(id: i32, index: i64, arena: Option<&mut Arena>, e: &mut Error) {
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
/// `aco_save_T` size/align.
pub static RETIRED_SCRATCH_LAYOUT: [usize; 2] =
    [mem::size_of::<AcoSave>(), mem::align_of::<AcoSave>()];
macro_rules! entry {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// Entry point of the retired `api/buffer.c`.
        pub extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
}
/// An entry that a script calls with a table `T` for the lines.
macro_rules! entry_script {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        pub fn $name<T: LineTable>($($arg:$ty),*) -> $ret {
            $body
        }
    };
}
macro_rules! entry_export {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// Entry point of the retired `api/buffer.c`.
        #[unsafe(export_name = $c)]
        pub extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
}
entry!("api_buf_ensure_loaded",entry_api_buf_ensure_loaded,safe,(id:i32,e:&mut Error)->*mut c_void,ensure_loaded(id,e).map_or(ptr::null_mut(),BufferRef::as_ptr));
entry!("nvim_buf_line_count",entry_nvim_buf_line_count,safe,(id:i32,e:&mut Error)->i64,count(id,e));
entry_export!("nvim_buf_attach",entry_nvim_buf_attach,safe,(c:u64,id:i32,send:bool,opts:Option<&mut AttachOptions>,e:&mut Error)->bool,attach(c,id,send,opts,e));
entry_export!("nvim_buf_detach",entry_nvim_buf_detach,safe,(c:u64,id:i32,e:&mut Error)->bool,detach(c,id,e));
entry_script!("nvim_buf_get_lines",entry_nvim_buf_get_lines,safe,(c:u64,id:i32,start:i64,end:i64,strict:bool,arena:Option<&mut Arena>,script:Option<&mut T>,e:&mut Error)->Array,get_lines(c,id,start,end,strict,arena,script,e));
/// `nvim_buf_get_lines()` for C code, as LuaJIT FFI finds it by name. The lines always come as an array,
/// also for a caller that names its Lua state.
///
/// It stands behind the entry of the same name: the build script takes the first one for Lua and RPC.
#[unsafe(export_name = "nvim_buf_get_lines")]
pub extern "C-unwind" fn exported_buf_get_lines(
    channel: u64,
    id: i32,
    start: i64,
    end: i64,
    strict: bool,
    arena: Option<&mut Arena>,
    _state: *mut c_void,
    error: &mut Error,
) -> Array {
    get_lines(
        channel,
        id,
        start,
        end,
        strict,
        arena,
        None::<&mut NoTable>,
        error,
    )
}
entry_export!("nvim_buf_set_lines",entry_nvim_buf_set_lines,safe,(c:u64,id:i32,start:i64,end:i64,strict:bool,replacement:Array,arena:Option<&mut Arena>,e:&mut Error)->(),set_lines(c,id,start,end,strict,replacement,arena,e));
entry!("nvim_buf_set_text",entry_nvim_buf_set_text,safe,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,replacement:Array,arena:Option<&mut Arena>,e:&mut Error)->(),set_text(c,id,sr,sc,er,ec,replacement,arena,e));
entry_script!("nvim_buf_get_text",entry_nvim_buf_get_text,safe,(c:u64,id:i32,sr:i64,sc:i64,er:i64,ec:i64,_opts:&EmptyOptions,arena:Option<&mut Arena>,script:Option<&mut T>,e:&mut Error)->Array,get_text(c,id,sr,sc,er,ec,arena,script,e));
entry!("nvim_buf_get_offset",entry_nvim_buf_get_offset,safe,(id:i32,index:i64,e:&mut Error)->i64,offset(id,index,e));
entry!("nvim_buf_get_var",entry_nvim_buf_get_var,safe,(id:i32,name:String,arena:Option<&mut Arena>,e:&mut Error)->Object,get_var(id,name,arena,e));
entry!("nvim_buf_get_changedtick",entry_nvim_buf_get_changedtick,safe,(id:i32,e:&mut Error)->i64,tick(id,e));
entry!("nvim_buf_get_keymap",entry_nvim_buf_get_keymap,safe,(id:i32,mode:String,arena:Option<&mut Arena>,e:&mut Error)->Array,get_keymap(id,mode,arena,e));
entry!("nvim_buf_set_keymap",entry_nvim_buf_set_keymap,safe,(c:u64,id:i32,mode:String,lhs:String,rhs:String,opts:Option<&mut mapping::KeymapOptions>,e:&mut Error)->(),modify_keymap::<false>(c,id,mode,lhs,rhs,opts,e));
entry!("nvim_buf_del_keymap",entry_nvim_buf_del_keymap,safe,(c:u64,id:i32,mode:String,lhs:String,e:&mut Error)->(),modify_keymap::<true>(c,id,mode,lhs,String{data:c"".as_ptr().cast_mut().cast(),size:0},None,e));
entry!("nvim_buf_set_var",entry_nvim_buf_set_var,safe,(id:i32,name:String,value:Object,e:&mut Error)->(),mutate_var::<false>(id,name,value,e));
entry!("nvim_buf_del_var",entry_nvim_buf_del_var,safe,(id:i32,name:String,e:&mut Error)->(),mutate_var::<true>(id,name,helpers::nil(),e));
entry!("nvim_buf_get_name",entry_nvim_buf_get_name,safe,(id:i32,e:&mut Error)->String,name(id,e));
entry!("nvim_buf_is_loaded",entry_nvim_buf_is_loaded,safe,(id:i32)->bool,is_loaded(id));
entry!("nvim_buf_delete",entry_nvim_buf_delete,safe,(id:i32,opts:&DeleteOptions,e:&mut Error)->(),delete(id,opts,e));
entry!("nvim_buf_is_valid",entry_nvim_buf_is_valid,safe,(id:i32)->bool,is_valid(id));
entry!("nvim_buf_del_mark",entry_nvim_buf_del_mark,safe,(id:i32,name:String,e:&mut Error)->bool,{
    let name_bytes = (!name.data.is_null()).then(|| helpers::string_bytes(&name));
    del_mark(id,name,name_bytes,e)
});
entry!("nvim_buf_set_mark",entry_nvim_buf_set_mark,safe,(id:i32,name:String,line:i64,col:i64,_opts:&EmptyOptions,e:&mut Error)->bool,{
    let name_bytes = (!name.data.is_null()).then(|| helpers::string_bytes(&name));
    set_mark(id,name,name_bytes,line,col,e)
});
entry_export!("nvim_buf_get_mark",entry_nvim_buf_get_mark,safe,(id:i32,name:String,arena:Option<&mut Arena>,e:&mut Error)->Array,{
    let name_bytes = (!name.data.is_null()).then(|| helpers::string_bytes(&name));
    get_mark(id,name_bytes,arena,e)
});
entry!("nvim__buf_stats",entry_nvim_buf_stats,safe,(id:i32,arena:Option<&mut Arena>,e:&mut Error)->Dict,stats(id,arena,e));
entry!("nvim_buf_set_name",entry_nvim_buf_set_name,safe,(id:i32,name:String,e:&mut Error)->(),set_name(id,name,e));
entry!("nvim_buf_call",entry_nvim_buf_call,safe,(id:i32,fun:i32,e:&mut Error)->Object,call(id,fun,e));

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

    let mut frame = BufCallFrame::new();
    let guard = BufCallGuard::enter(b, &mut frame);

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
            helpers::clear_error(&mut err);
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
    use super::{delete_action, delete_flags, take_callbacks};
    use super::{first_newline_before_nul, replace_newlines_before_nul, translate_nl_to_nul_into};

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
    fn translate_nl_to_nul_stops_at_existing_nul() {
        let mut dst = [0xFFu8; 9];
        translate_nl_to_nul_into(b"a\nb\nc\0d\ne", 1, &mut dst);
        assert_eq!(&dst, b"a\0b\0c\0d\ne");

        let mut single = [0xFFu8; 4];
        translate_nl_to_nul_into(b"abc\n", 3, &mut single);
        assert_eq!(&single, b"abc\0");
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
        assert_eq!(delete_action(&unload_force), 2);
        assert_eq!(
            delete_flags(&unload_force),
            crate::value::window::FORCE_BUFFER_FLAG
        );

        let wipe_noforce = super::DeleteOptions {
            present: 0,
            force: false,
            unload: false,
        };
        assert_eq!(delete_action(&wipe_noforce), 4);
        assert_eq!(delete_flags(&wipe_noforce), 0);

        assert_eq!(super::RETIRED_SCRATCH_LAYOUT, [56, 8]);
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
        take_callbacks(&mut opts, &mut cb);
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
    fn new_lines_join_the_old_parts_and_store_a_nul_as_newline() {
        let mut line = b"longer than any line here".to_vec();
        let mut lines = |texts: &[&[u8]], prefix: &[u8], suffix: &[u8]| {
            let new = super::NewLines {
                texts,
                prefix,
                suffix,
            };
            let mut all = Vec::new();
            for index in 0..texts.len() {
                new.write(index, &mut line);
                all.extend_from_slice(&line);
            }
            all
        };
        assert_eq!(lines(&[b""], b"", b""), b"\0");
        assert_eq!(lines(&[b"x\0y"], b"pre", b"suf"), b"prex\nysuf\0");
        assert_eq!(lines(&[b"a", b"b\0", b"c"], b"<", b">"), b"<a\0b\n\0c>\0");
    }

    #[test]
    fn mark_name_validates_single_byte_and_formats_invalid_error() {
        let mut err = super::empty_error();
        assert_eq!(super::mark_name(Some(b"a"), &mut err), Some(b'a'));
        assert_eq!(err.kind, -1);

        assert_eq!(super::mark_name(Some(b"ab\0cd"), &mut err), None);
        assert_eq!(err.kind, 1);
        super::helpers::clear_error(&mut err);

        assert_eq!(super::mark_name(None, &mut err), None);
        assert_eq!(err.kind, 1);
        super::helpers::clear_error(&mut err);
    }
}
