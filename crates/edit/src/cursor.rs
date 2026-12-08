//! Cursor bounds, visual-column movement, and horizontal scrolling.
pub mod mouse;
pub mod plines;
pub mod retired;
pub mod shape;
pub mod shape_retired;
pub mod upcall_exports;
pub mod viewport;
use crate::input::edit::text::CharacterSizeContext;
use crate::value::mbyte::Position;
use crate::value::operators::XmallocLineBuf;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};

/// Pure Safe Rust builder for padding a line with spaces at EOL during virtualedit `coladvance2`.
fn build_virtualedit_eol_pad(line: &[u8], idx: usize, pad_spaces: usize) -> XmallocLineBuf {
    let prefix = &line[..idx.min(line.len())];
    let mut out = XmallocLineBuf::with_capacity(prefix.len() + pad_spaces);
    out.push_slice(prefix);
    out.push_repeat(b' ', pad_spaces);
    out
}

/// Pure Safe Rust builder for expanding a single character (typically TAB) into spaces during
/// virtualedit `coladvance2`.
fn build_virtualedit_tab_expand(line: &[u8], idx: usize, tab_cells: usize) -> XmallocLineBuf {
    let prefix_end = idx.min(line.len());
    let tail = line.get(prefix_end + 1..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(prefix_end + tab_cells + tail.len());
    out.push_slice(&line[..prefix_end]);
    out.push_repeat(b' ', tab_cells);
    out.push_slice(tail);
    out
}

/// Pure Safe Rust wrap-clamped target column calculation for `coladvance2` when `finetune` is set.
fn clamp_wrap_wcol(wcol: i32, width: i32, line_vcol_max: i32, in_insert: bool) -> i32 {
    if width > 0 && wcol / width > line_vcol_max / width && (!in_insert || wcol > line_vcol_max + 1)
    {
        (line_vcol_max / width + 1) * width - 1
    } else {
        wcol
    }
}

/// Pure Safe Rust virtualedit `coladd` (`extra`) calculation for `coladvance2` finetuning.
fn compute_virtualedit_extra(wcol: i32, col: i32, view_width: i32) -> i32 {
    let diff = wcol - col;
    if diff > 0 && diff < MAXCOL - 2 * view_width {
        diff
    } else {
        0
    }
}

/// Pure Safe Rust cursor-column bounds clamp for `check_cursor_col`.
/// Returns `(clamped_col, needs_mb_adjust)`.
fn clamp_cursor_col_bounds(col: i32, len: i32, allow_past_eol: bool) -> (i32, bool) {
    if len == 0 {
        (0, false)
    } else if col >= len {
        if allow_past_eol {
            (len, false)
        } else {
            (len - 1, true)
        }
    } else if col < 0 {
        (0, false)
    } else {
        (col, false)
    }
}

/// Pure Safe Rust visual-start bounds clamp for `check_visual_pos`.
fn clamp_visual_pos(pos: &mut Position, line_count: i32, line_len: impl FnOnce(i32) -> i32) {
    if pos.line > line_count {
        pos.line = line_count;
        pos.col = 0;
        pos.extra = 0;
    } else {
        let len = line_len(pos.line);
        if pos.col > len {
            pos.col = len;
            pos.extra = 0;
        }
    }
}
#[repr(C)]
pub struct CharSize {
    pub width: i32,
    pub head: i32,
}
/// `offsetof(buf_T, b_ml.ml_line_count)`
pub const BUF_LINES: usize = 8;
/// `offsetof(win_T, w_set_curswant)`
pub(crate) const WIN_SET_CURSWANT: usize = 152;
#[inline]
fn current_win() -> *mut *mut c_void {
    crate::startup::globals_retired::curwin.get().cast()
}
#[inline]
fn current_buf() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf.get().cast()
}
#[inline]
fn state_ptr() -> *const i32 {
    crate::startup::globals_retired::State
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn visual_active_ptr() -> *const bool {
    crate::startup::globals_retired::VIsual_active
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn selection_ptr() -> *const *mut u8 {
    crate::startup::globals_retired::p_sel
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn visual_ptr() -> *mut Position {
    crate::startup::globals_retired::VIsual.get().cast()
}
const MAXCOL: i32 = 0x7fffffff;
const W_CURSOR: usize = 136;
pub(crate) unsafe fn field<T>(p: *const c_void, offset: usize) -> *mut T {
    // SAFETY: Caller supplies a valid struct pointer and known field byte offset.
    unsafe { p.cast::<u8>().add(offset).cast_mut().cast() }
}
pub(crate) unsafe fn load<T: Copy>(p: *const c_void, offset: usize) -> T {
    // SAFETY: Caller supplies a valid struct pointer and known aligned field byte offset.
    unsafe { ptr::read(field(p, offset)) }
}
fn cursor(w: WindowRef) -> *mut Position {
    // SAFETY: `WindowRef` carries a live `win_T` pointer; `W_CURSOR` is `offsetof(win_T, w_cursor)`.
    unsafe { field(w.as_ptr(), W_CURSOR) }
}
fn one_more(wcol: i32, flags: u32) -> bool {
    // SAFETY: Single-threaded editor runtime; `State`, `VIsual_active`, and `p_sel` are live globals.
    unsafe {
        *state_ptr() & (0x10 | 0x80) != 0
            || reovim_base::editor_globals::restart_edit() != 0
            || *visual_active_ptr() && **selection_ptr() != b'o'
            || flags & 8 != 0 && wcol < MAXCOL
    }
}
fn coladvance2(
    w: WindowRef,
    pos: &mut Position,
    addspaces: bool,
    finetune: bool,
    wcol_arg: i32,
    context: &mut CharacterSizeContext,
) -> i32 {
    let w_ptr = w.as_ptr();
    let ctx_ptr = (&raw mut *context).cast();
    let pos_ptr = &raw mut *pos;
    // SAFETY: `WindowRef` carries a live `win_T` pointer; `pos` and `context` are valid `&mut` refs.
    unsafe {
        let mut wcol = wcol_arg;
        let mut col = 0i32;
        let mut head = 0;
        let more = one_more(wcol, crate::cursor::retired::get_ve_flags(w_ptr));
        let b: *mut c_void = w.read(win::BUFFER).cast();
        let line = crate::storage::memline::reovim_ml_get_buf(b, pos.line);
        let linelen = crate::storage::memline::reovim_ml_get_length(b, pos.line);
        let mut idx;
        if wcol == MAXCOL {
            idx = linelen - 1 + i32::from(more);
            col = wcol;
            if (addspaces || finetune) && !*visual_active_ptr() {
                let want = plines::reovim_linetabsize(w_ptr, pos.line) + i32::from(more);
                *w.field(win::CURSWANT) = if want > 0 { want - 1 } else { want };
            }
        } else {
            let width = w.read(win::VIEW_WIDTH) - viewport::reovim_win_col_off(w_ptr);
            let mut csize = 0;
            if finetune
                && w.read(win::WRAP) != 0
                && w.read(win::VIEW_WIDTH) != 0
                && wcol >= width
                && width > 0
            {
                csize = plines::reovim_linetabsize_eol(w_ptr, pos.line);
                if csize > 0 {
                    csize -= 1;
                }
                wcol = clamp_wrap_wcol(wcol, width, csize, *state_ptr() & 0x10 != 0);
            }
            let typ = plines::init(
                &mut *ctx_ptr,
                WindowRef::from_raw_unchecked(w_ptr),
                pos.line,
                core::ffi::CStr::from_ptr(line.cast()),
            );
            let mut ci = crate::render::char_info(line);
            while col <= wcol && *ci.ptr != 0 {
                let size = plines::size_decoded(&mut *ctx_ptr, typ, ci, col);
                csize = size.width;
                head = size.head;
                col += size.width;
                let next = ci.ptr.add(ci.chr.len as usize);
                ci = if *next < 0x80 {
                    crate::render::char_info(next)
                } else {
                    crate::render::reovim_utfc_next_direct(
                        ci,
                        crate::grapheme::utf8proc_grapheme_break_stateful,
                        crate::value::mbyte::arabic_shaping(),
                    )
                };
            }
            idx = ci.ptr.offset_from(line) as i32;
            if col > wcol
                || (!crate::foundations::state_retired::entry_virtual_active(w_ptr) && !more)
            {
                idx -= 1;
                csize -= head;
                col -= csize;
            }
            if crate::foundations::state_retired::entry_virtual_active(w_ptr)
                && addspaces
                && wcol >= 0
                && ((col != wcol && col != wcol + 1) || csize > 1)
            {
                let line_slice = core::slice::from_raw_parts(line, linelen.max(0) as usize);
                if *line.add(idx as usize) == 0 {
                    let correct = wcol - col;
                    let newline =
                        build_virtualedit_eol_pad(line_slice, idx as usize, correct as usize)
                            .into_xmalloc_cstr();
                    crate::storage::memline::native::ml_replace(pos.line, newline, false);
                    crate::storage::change::retired::inserted_bytes(pos.line, idx, 0, correct);
                    idx += correct;
                    col = wcol;
                } else {
                    let correct = wcol - col - csize + 1;
                    if -correct > csize {
                        return 0;
                    }
                    let newline =
                        build_virtualedit_tab_expand(line_slice, idx as usize, csize as usize)
                            .into_xmalloc_cstr();
                    crate::storage::memline::native::ml_replace(pos.line, newline, false);
                    crate::storage::change::retired::inserted_bytes(pos.line, idx, 1, csize);
                    idx += csize - 1 + correct;
                    col += correct;
                }
            }
        }
        pos.col = idx.max(0);
        pos.extra = 0;
        if finetune {
            if wcol == MAXCOL {
                if !more {
                    let (mut s, mut e) = (0, 0);
                    plines::vcol(w, pos, Some(&mut s), None, Some(&mut e));
                    pos.extra = e - s;
                }
            } else {
                let view_width = w.read(win::VIEW_WIDTH);
                pos.extra = compute_virtualedit_extra(wcol, col, view_width);
                col += wcol - col;
            }
        }
        crate::value::marks::retired::entry_mark_mb_adjustpos(b, pos_ptr);
        i32::from(wcol >= 0 && col >= wcol)
    }
}
pub fn reovim_coladvance_force(wcol: i32) -> i32 {
    let mut context = crate::input::empty_character_size_context();
    // SAFETY: Single-threaded editor runtime; `curwin` and its cursor are live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        let rc = coladvance2(w, &mut *cursor(w), true, false, wcol, &mut context);
        if wcol == MAXCOL {
            *w.field(win::VALID) &= !4;
        } else {
            viewport::reovim_set_valid_virtcol(w.as_ptr(), wcol);
        }
        rc
    }
}
pub fn reovim_coladvance(w: WindowRef, wcol: i32) -> i32 {
    let mut context = crate::input::empty_character_size_context();
    // SAFETY: `WindowRef` carries a live `win_T` pointer; `curwin` is live.
    unsafe {
        let p = &mut *cursor(w);
        let rc = coladvance2(
            w,
            p,
            false,
            crate::foundations::state_retired::entry_virtual_active(w.as_ptr()),
            wcol,
            &mut context,
        );
        if wcol == MAXCOL || rc == 0 {
            *w.field(win::VALID) &= !4;
        } else if *crate::storage::memline::reovim_ml_get_buf(w.read(win::BUFFER).cast(), p.line)
            .add(p.col as usize)
            != b'\t'
        {
            viewport::reovim_set_valid_virtcol(*current_win(), wcol);
        }
        rc
    }
}
pub(crate) fn get_cursor_rel_lnum(w: WindowRef, line: i32) -> i32 {
    // SAFETY: `WindowRef` carries a live `win_T` pointer.
    unsafe {
        let cur = (*cursor(w)).line;
        if line == cur || !crate::cursor::retired::any_fold(w) {
            return line - cur;
        }
        let (mut from, to) = (line.min(cur), line.max(cur));
        let mut result = 0;
        while from < to {
            crate::fold::retired::entry_hasFolding(w.as_ptr(), from, ptr::null_mut(), &mut from);
            from += 1;
            result += 1;
        }
        if from > to {
            result -= 1;
        }
        if line < cur { -result } else { result }
    }
}
/// # Safety
/// `w` must be a valid live `win_T` pointer.
pub unsafe fn reovim_get_cursor_rel_lnum(w: *mut c_void, line: i32) -> i32 {
    // SAFETY: Caller guarantees `w` is a valid live `win_T` pointer.
    get_cursor_rel_lnum(unsafe { WindowRef::from_raw_unchecked(w) }, line)
}
pub(crate) fn check_cursor_lnum(w: WindowRef) {
    // SAFETY: `WindowRef` carries a live `win_T` pointer whose `w_buffer` is valid.
    unsafe {
        let p = &mut *cursor(w);
        let count = BufferRef::from_raw_unchecked(w.read(win::BUFFER).cast()).read(buf::LINES);
        if p.line > count
            && !crate::fold::retired::entry_hasFolding(
                w.as_ptr(),
                count,
                &raw mut p.line,
                ptr::null_mut(),
            )
        {
            p.line = count;
        }
        if p.line <= 0 {
            p.line = 1;
        }
    }
}
/// # Safety
/// `w` must be a valid live `win_T` pointer.
pub unsafe fn reovim_check_cursor_lnum(w: *mut c_void) {
    // SAFETY: Caller guarantees `w` is a valid live `win_T` pointer.
    check_cursor_lnum(unsafe { WindowRef::from_raw_unchecked(w) });
}
pub(crate) fn check_cursor_col(w: WindowRef) {
    let w_ptr = w.as_ptr();
    // SAFETY: `WindowRef` carries a live `win_T` pointer whose `w_buffer` is valid.
    unsafe {
        let p = &mut *cursor(w);
        let oldcol = p.col;
        let oldadd = p.col.wrapping_add(p.extra);
        let flags = crate::cursor::retired::get_ve_flags(w_ptr);
        let b: *mut c_void = w.read(win::BUFFER).cast();
        let len = crate::storage::memline::reovim_ml_get_length(b, p.line);
        let allow_past_eol =
            one_more(0, flags) || crate::foundations::state_retired::entry_virtual_active(w_ptr);
        let (clamped_col, needs_mb_adjust) = clamp_cursor_col_bounds(p.col, len, allow_past_eol);
        p.col = clamped_col;
        if needs_mb_adjust {
            crate::value::marks::retired::entry_mark_mb_adjustpos(b, &raw mut *p);
        }
        if oldcol == MAXCOL {
            p.extra = 0;
        } else if flags == 4 {
            if oldadd > p.col {
                p.extra = oldadd - p.col;
                if p.col + 1 < len {
                    let (mut s, mut e) = (0, 0);
                    plines::vcol(w, p, Some(&mut s), None, Some(&mut e));
                    p.extra = p.extra.min(e - s);
                }
            } else {
                p.extra = 0;
            }
        }
    }
}
/// # Safety
/// `w` must be a valid live `win_T` pointer.
pub unsafe fn reovim_check_cursor_col(w: *mut c_void) {
    // SAFETY: Caller guarantees `w` is a valid live `win_T` pointer.
    check_cursor_col(unsafe { WindowRef::from_raw_unchecked(w) });
}
pub fn reovim_check_visual_pos() {
    // SAFETY: Single-threaded editor runtime; `VIsual` and `curbuf` are live globals.
    unsafe {
        let p = &mut *visual_ptr();
        let count = BufferRef::from_raw_unchecked(*current_buf()).read(buf::LINES);
        clamp_visual_pos(p, count, |line| {
            crate::storage::memline::reovim_ml_get_length(*current_buf(), line)
        });
    }
}
pub fn reovim_set_leftcol(left: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curwin` is live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        let w_ptr = w.as_ptr();
        if w.read(win::LEFTCOL) == left {
            return false;
        }
        *w.field(win::LEFTCOL) = left;
        viewport::reovim_changed_cline_bef_curs(w_ptr);
        let last =
            i64::from(left + w.read(win::VIEW_WIDTH) - viewport::reovim_win_col_off(w_ptr) - 1);
        viewport::reovim_validate_virtcol(w_ptr);
        let mut moved = false;
        let siso = self::retired::get_sidescrolloff_value(w_ptr);
        if w.read(win::VIRTUAL_COLUMN) > (last - siso) as i32 {
            moved = true;
            reovim_coladvance(w, (last - siso) as i32);
        } else if i64::from(w.read(win::VIRTUAL_COLUMN)) < i64::from(w.read(win::LEFTCOL)) + siso {
            moved = true;
            reovim_coladvance(w, (i64::from(w.read(win::LEFTCOL)) + siso) as i32);
        }
        let (mut start, mut end) = (0, 0);
        plines::vvcol(w, &mut *cursor(w), Some(&mut start), None, Some(&mut end));
        if end > last as i32 {
            moved = true;
            reovim_coladvance(w, start - 1);
        } else if start < w.read(win::LEFTCOL) {
            moved = true;
            if reovim_coladvance(w, end + 1) == 0 {
                *w.field(win::LEFTCOL) = start;
                viewport::reovim_changed_cline_bef_curs(w_ptr);
            }
        }
        if moved {
            *w.field(win::SET_CURSWANT) = 1;
        }
        crate::cursor::retired::redraw(w);
        moved
    }
}
pub fn reovim_char_before_cursor() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        let p = cursor(w);
        if (*p).col == 0 {
            return -1;
        }
        let s = crate::storage::memline::reovim_ml_get_buf(*current_buf(), (*p).line);
        let text = s.add((*p).col as usize);
        let len = crate::value::mbyte::reovim_utf_head_off(s, text.sub(1)) + 1;
        crate::utf8::reovim_utf_ptr2char(text.sub(len as usize))
    }
}
pub fn reovim_get_cursor_line_ptr() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        crate::storage::memline::reovim_ml_get_buf(*current_buf(), (*cursor(w)).line)
    }
}
pub fn reovim_get_cursor_pos_ptr() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live and `col` is in bounds.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        reovim_get_cursor_line_ptr().add((*cursor(w)).col as usize)
    }
}
pub fn reovim_get_cursor_line_len() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        crate::storage::memline::reovim_ml_get_length(*current_buf(), (*cursor(w)).line)
    }
}
pub fn reovim_get_cursor_pos_len() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` is live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        reovim_get_cursor_line_len() - (*cursor(w)).col
    }
}
pub fn reovim_gchar_cursor() -> i32 {
    // SAFETY: `reovim_get_cursor_pos_ptr` returns a valid NUL-terminated UTF-8 pointer into `curbuf`.
    unsafe { crate::utf8::reovim_utf_ptr2char(reovim_get_cursor_pos_ptr()) }
}
pub fn reovim_pchar_cursor(character: u8) {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live and `col` is in bounds.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        let position = cursor(w);
        let text = crate::storage::memline::reovim_ml_get_mut(*current_buf(), (*position).line);
        *text.add((*position).col as usize) = character;
    }
}
pub fn reovim_inc_cursor() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` is live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        crate::storage::memline::reovim_ml_increment(cursor(w))
    }
}
pub fn reovim_dec_cursor() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` is live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        crate::storage::memline::reovim_ml_decrement(cursor(w))
    }
}
pub(crate) fn check_cursor(w: WindowRef) {
    check_cursor_lnum(w);
    check_cursor_col(w);
}
/// # Safety
/// `window` must be a valid live `win_T` pointer.
pub unsafe fn reovim_check_cursor(window: *mut c_void) {
    // SAFETY: Caller guarantees `window` is a valid live `win_T` pointer.
    check_cursor(unsafe { WindowRef::from_raw_unchecked(window) });
}
pub fn reovim_check_pos(buffer: BufferRef, position: &mut Position) {
    // SAFETY: `BufferRef` carries a live `buf_T` pointer.
    unsafe {
        position.line = position.line.min(buffer.read(buf::LINES));
        if position.col > 0 {
            position.col = position
                .col
                .min(crate::storage::memline::reovim_ml_get_length(
                    buffer.as_ptr(),
                    position.line,
                ));
        }
    }
}
pub fn reovim_adjust_cursor_col() {
    // SAFETY: Single-threaded editor runtime; `curwin`, `VIsual_active`, and `p_sel` are live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        if (*cursor(w)).col > 0
            && (!*visual_active_ptr() || **selection_ptr() == b'o')
            && reovim_gchar_cursor() == 0
        {
            (*cursor(w)).col -= 1;
        }
    }
}
pub fn reovim_getviscol() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` is live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        let mut column = 0;
        plines::vvcol(w, &mut *cursor(w), Some(&mut column), None, None);
        column
    }
}
pub fn reovim_getviscol2(column: i32, extra: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` is live.
    unsafe {
        let w = WindowRef::from_raw_unchecked(*current_win());
        let mut position = Position {
            line: (*cursor(w)).line,
            col: column,
            extra,
        };
        let mut result = 0;
        plines::vvcol(w, &mut position, Some(&mut result), None, None);
        result
    }
}
pub fn reovim_getvpos(window: WindowRef, position: &mut Position, column: i32) -> i32 {
    let mut context = crate::input::empty_character_size_context();
    let virtual_active = {
        // SAFETY: `WindowRef` carries a live `win_T` pointer.
        unsafe { crate::foundations::state_retired::entry_virtual_active(window.as_ptr()) }
    };
    coladvance2(
        window,
        position,
        false,
        virtual_active,
        column,
        &mut context,
    )
}

pub unsafe fn init_size(
    context: *mut c_void,
    window: *mut c_void,
    line: i32,
    text: *mut u8,
) -> bool {
    // SAFETY: Caller supplies valid `CharacterSizeContext`, `win_T`, and NUL-terminated line ptrs.
    unsafe {
        plines::init(
            &mut *context.cast(),
            WindowRef::from_raw_unchecked(window),
            line,
            core::ffi::CStr::from_ptr(text.cast()),
        )
    }
}
pub unsafe fn char_size(
    fast: bool,
    column: i32,
    text: *mut u8,
    character: i32,
    context: *mut c_void,
) -> CharSize {
    // SAFETY: Caller supplies valid `CharacterSizeContext` and NUL-terminated line pointers.
    unsafe {
        plines::size(
            &mut *context.cast(),
            fast,
            core::ffi::CStr::from_ptr(text.cast()),
            column,
            character,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtualedit_line_builders_pad_eol_and_expand_tabs() {
        let padded = build_virtualedit_eol_pad(b"hello", 5, 3);
        assert_eq!(padded.as_slice(), b"hello   ");

        let expanded = build_virtualedit_tab_expand(b"a\tbc", 1, 4);
        assert_eq!(expanded.as_slice(), b"a    bc");

        let expanded_end = build_virtualedit_tab_expand(b"a\t", 1, 3);
        assert_eq!(expanded_end.as_slice(), b"a   ");
    }

    #[test]
    fn cursor_bounds_wrap_and_visual_clamps_are_pure_safe_rust() {
        assert_eq!(clamp_wrap_wcol(25, 10, 14, false), 19);
        assert_eq!(clamp_wrap_wcol(15, 10, 14, true), 15);
        assert_eq!(clamp_wrap_wcol(25, 10, 14, true), 19);
        assert_eq!(clamp_wrap_wcol(8, 10, 14, false), 8);

        assert_eq!(compute_virtualedit_extra(15, 10, 80), 5);
        assert_eq!(compute_virtualedit_extra(10, 10, 80), 0);
        assert_eq!(compute_virtualedit_extra(MAXCOL, 0, 80), 0);

        assert_eq!(clamp_cursor_col_bounds(5, 0, false), (0, false));
        assert_eq!(clamp_cursor_col_bounds(5, 5, false), (4, true));
        assert_eq!(clamp_cursor_col_bounds(5, 5, true), (5, false));
        assert_eq!(clamp_cursor_col_bounds(-2, 5, false), (0, false));
        assert_eq!(clamp_cursor_col_bounds(2, 5, false), (2, false));

        let mut pos = Position {
            line: 10,
            col: 5,
            extra: 2,
        };
        clamp_visual_pos(&mut pos, 8, |_| 99);
        assert_eq!((pos.line, pos.col, pos.extra), (8, 0, 0));

        let mut pos2 = Position {
            line: 4,
            col: 12,
            extra: 3,
        };
        clamp_visual_pos(&mut pos2, 8, |_| 6);
        assert_eq!((pos2.line, pos2.col, pos2.extra), (4, 6, 0));
    }
}
