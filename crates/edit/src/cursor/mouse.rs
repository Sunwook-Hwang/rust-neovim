//! Mouse byte/virtual-column and screen-line decisions reuse the window text owner.
pub mod click;
pub mod control;
pub mod jump;
pub mod retired;
use super::viewport::{
    buffer, position, reovim_win_col_off as col_off, reovim_win_col_off2 as col_off2,
};
use super::{field, load, plines};
pub(crate) use crate::value::abi_types::BUFFER_CHARTAB;
use crate::value::mbyte::Position;
use core::{cell::RefCell, ffi::c_void, ptr};

/// Pure Safe Rust decision for the click/drag/release gate in `reovim_do_mouse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClickGate {
    Proceed,
    Ignore,
}

/// Safe Rust runtime state for cursor mouse handling, replacing 7 raw `SyncCell` globals
/// in `cursor/mouse/retired.rs`.
pub(super) struct MouseRuntimeState {
    pub(super) orig_topline: i32,
    pub(super) orig_topfill: i32,
    pub(super) got_click: bool,
    pub(super) dragwin: *mut c_void,
    pub(super) jump: jump::State,
    pub(super) in_tab_line: bool,
    pub(super) original_cursor: Position,
}

impl MouseRuntimeState {
    const fn new() -> Self {
        Self {
            orig_topline: 0,
            orig_topfill: 0,
            got_click: false,
            dragwin: ptr::null_mut(),
            jump: jump::State::new(),
            in_tab_line: false,
            original_cursor: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
        }
    }

    pub(super) fn set_topline(&mut self, topline: i32, topfill: i32) {
        self.orig_topline = topline;
        self.orig_topfill = topfill;
    }

    pub(super) fn reset_dragwin(&mut self) {
        self.dragwin = ptr::null_mut();
    }

    pub(super) fn finish_release_flags(&mut self, mut flags: i32) -> i32 {
        if flags & 0x20 != 0 {
            if !self.dragwin.is_null() && self.jump.dragged == 0 {
                flags &= !(1 | 4);
            }
            self.dragwin = ptr::null_mut();
            self.jump.dragged = 0;
        }
        flags
    }

    pub(super) fn begin_click_or_release(&mut self, is_click: bool, is_drag: bool) -> ClickGate {
        if is_click {
            self.got_click = true;
            ClickGate::Proceed
        } else {
            if !self.got_click {
                return ClickGate::Ignore;
            }
            if !is_drag {
                self.got_click = false;
                if self.in_tab_line {
                    self.in_tab_line = false;
                    return ClickGate::Ignore;
                }
            }
            ClickGate::Proceed
        }
    }
}

std::thread_local! {
    static MOUSE_STATE: RefCell<MouseRuntimeState> = const { RefCell::new(MouseRuntimeState::new()) };
}

#[inline]
pub(super) fn with_mouse_state<R>(f: impl FnOnce(&mut MouseRuntimeState) -> R) -> R {
    MOUSE_STATE.with(|s| f(&mut s.borrow_mut()))
}
#[inline(always)]
pub(super) fn mouse_model() -> *const *mut u8 {
    crate::startup::globals_retired::p_mousem
        .get()
        .cast_const()
        .cast()
}
use super::plines::next;
/// Convert a virtual column to a byte column in `w`'s line `n`.
///
/// # Safety
/// `w` must be a live `win_T` pointer; `add` is either null or a writable `i32`.
#[inline(never)]
pub unsafe fn reovim_vcol2col(w: *mut c_void, n: i32, target: i32, add: *mut i32) -> i32 {
    // SAFETY: Caller guarantees `w` is a live `win_T` and `add` is null or writable.
    unsafe {
        let win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
        let line = crate::storage::memline::reovim_ml_get_buf(buffer(win), n);
        let mut scratch = crate::input::empty_character_size_context();
        let context = &raw mut scratch;
        let typ = plines::reovim_init_charsize_arg(context, w, n, line);
        let mut ci = crate::render::char_info(line);
        let mut col = 0;
        while col < target && *ci.ptr != 0 {
            let size = if typ {
                plines::reovim_charsize_fast(context, ci.ptr, col, ci.chr.value)
            } else {
                plines::reovim_charsize_regular(context, ci.ptr, col, ci.chr.value)
            };
            let after = col + size.width;
            if after > target {
                break;
            }
            col = after;
            ci = next(ci);
        }
        if let Some(add_out) = add.as_mut() {
            *add_out = target - col;
        }
        ci.ptr.offset_from(line) as i32
    }
}
/// Compute buffer line and virtual column from window-relative mouse coordinates.
///
/// # Safety
/// `w` must be a live `win_T` pointer; `rowp`, `colp`, and `linep` must be valid writable `i32`s.
pub unsafe fn reovim_mouse_comp_pos(
    w: *mut c_void,
    rowp: *mut i32,
    colp: *mut i32,
    linep: *mut i32,
) -> bool {
    // SAFETY: Caller guarantees `w` is a live `win_T` and output pointers are valid.
    unsafe {
        let win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).as_live();
        let buf = win.buffer().expect("live w_buffer");
        let mut col = *colp;
        let mut row = *rowp;
        let mut past = false;
        if win.read(reovim_state::typed_refs::win::RIGHTLEFT) != 0 {
            col = win.view_width() - 1 - col;
        }
        let mut n = win.topline();
        while row > 0 {
            let mut count = if plines::reovim_win_may_fill(w) {
                row -= if n == win.topline() {
                    win.topfill()
                } else {
                    plines::reovim_win_get_fill(w, n)
                };
                plines::reovim_plines_win_nofill(w, n, false)
            } else {
                plines::reovim_plines_win(w, n, false)
            };
            if win.skipcol() > 0 && n == win.topline() {
                let width = win.view_width() - super::viewport::col_off(win.raw());
                if width > 0 {
                    let skip = win.skipcol();
                    count -= if skip > width {
                        (skip - width) / (width + super::viewport::col_off2(win.raw())) + 1
                    } else {
                        i32::from(skip > 0)
                    };
                }
            }
            if count > row {
                break;
            }
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                ptr::null_mut(),
                &mut n,
            );
            if n == buf.line_count() {
                past = true;
                break;
            }
            row -= count;
            n += 1;
        }
        while n < buf.line_count()
            && crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(w, n - 1, false)
        {
            n += 1;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                ptr::null_mut(),
                &mut n,
            );
        }
        if !past {
            let off = super::viewport::col_off(win.raw()) - super::viewport::col_off2(win.raw());
            col = col.max(off);
            col += row * (win.view_width() - off);
            if n == win.topline() {
                col += win.skipcol();
            }
        }
        if win.read(reovim_state::typed_refs::win::WRAP) == 0 {
            col += win.leftcol();
        }
        col -= super::viewport::col_off(win.raw());
        col = col.max(0);
        *colp = col;
        *rowp = row;
        *linep = n;
        past
    }
}
fn line_len(n: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` and line `n` are valid.
    unsafe {
        let win = *crate::value::window::host::current_win();
        let mut col = 0;
        let mut line = crate::storage::memline::reovim_ml_get(n);
        if *line != 0 {
            loop {
                let width = plines::reovim_win_chartabsize(win, line, col);
                line = line.add(crate::grapheme::reovim_utfc_ptr2len(
                    line,
                    crate::value::mbyte::retired::utf_composinglike,
                ) as usize);
                if *line == 0 {
                    break;
                }
                col += width;
            }
        }
        col
    }
}
fn longest() -> i32 {
    let win = crate::value::window::host::curwin_live().expect("live curwin");
    let buf = crate::value::window::host::curbuf_live().expect("live curbuf");
    let cursor_line = super::cursor_pos(win.raw()).line;
    let topline = win.topline();
    let botline = win.botline();
    if topline <= cursor_line && botline > cursor_line && botline <= buf.line_count() + 1 {
        let mut best = 0;
        let mut maximum = 0;
        for n in topline..botline {
            let length = line_len(n);
            if length > maximum
                || (length == maximum && (n - cursor_line).abs() < (best - cursor_line).abs())
            {
                maximum = length;
                best = n;
            }
        }
        best
    } else {
        cursor_line
    }
}
fn class(bytes: &[u8], table: &[u64; 4]) -> i32 {
    let c = bytes.first().copied().unwrap_or(0);
    let property = crate::value::mbyte::retired::reovim_unicode_property;
    if crate::utf8::lead_length(c) > 1 {
        return crate::unicode::mb_class_slice(bytes, table, |ch| property(ch));
    }
    if c == b' ' || c == b'\t' {
        return 0;
    }
    if crate::unicode::isword_with(i32::from(c), table, |ch| property(ch)) {
        return 2;
    }
    if c != 0 && b"-+*/%<>&|^!=".contains(&c) {
        1
    } else {
        i32::from(c)
    }
}
fn word_start(p: &mut Position) {
    let table = crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .read(reovim_state::typed_refs::buf::CHARTAB);
    super::with_buf_line(super::curbuf(), p.line, |bytes| {
        let mut col = (p.col.max(0) as usize).min(bytes.len());
        let category = class(&bytes[col..], &table);
        while col > 0 {
            let mut prev = col - 1;
            prev -= crate::value::mbyte::utf_head_off_slice(bytes, prev);
            if class(&bytes[prev..], &table) != category {
                break;
            }
            col = prev;
        }
        p.col = col as i32;
    });
}
fn word_end(p: &mut Position) {
    // SAFETY: Single-threaded editor runtime; `p_sel` is a live optional NUL-terminated option pointer.
    let sel_exclusive = unsafe {
        let sel: *const *mut u8 = crate::startup::globals_retired::p_sel
            .get()
            .cast_const()
            .cast();
        !(*sel).is_null() && **sel == b'e'
    };
    let table = crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .read(reovim_state::typed_refs::buf::CHARTAB);
    let arabic = crate::value::mbyte::arabic_shaping();
    super::with_buf_line(super::curbuf(), p.line, |bytes| {
        let mut col = (p.col.max(0) as usize).min(bytes.len());
        if sel_exclusive && col > 0 {
            col -= 1;
            col -= crate::value::mbyte::utf_head_off_slice(bytes, col);
        }
        let category = class(&bytes[col..], &table);
        while col < bytes.len() && bytes[col] != 0 {
            let next_col = col
                + crate::grapheme::cluster_len_slice::<false>(
                    &bytes[col..],
                    arabic,
                    |c1, c2, st| crate::utf8proc::grapheme_break_stateful(c1, c2, Some(st)),
                );
            if class(&bytes[next_col..], &table) != category {
                if sel_exclusive {
                    col = next_col;
                }
                break;
            }
            col = next_col;
        }
        p.col = col as i32;
    });
}
fn grid_window(gridp: &mut i32, rowp: &mut i32, colp: &mut i32) -> *mut c_void {
    // SAFETY: Single-threaded editor runtime; screen grids and window list are live.
    unsafe {
        if *gridp
            == (*crate::startup::globals_retired::msg_grid
                .get()
                .cast::<crate::value::abi_types::ScreenGrid>())
            .handle
        {
            *rowp += *crate::startup::globals_retired::msg_grid_pos
                .get()
                .cast_const()
                .cast::<i32>();
            *gridp = 1;
        } else if *gridp > 1 {
            let w = crate::upcalls_l6_grid::reovim_upcall_l6g_get_win_by_grid_handle(*gridp);
            if let Some(win) = reovim_state::typed_refs::LiveWindow::from_raw(w)
                && !(*win
                    .field_ptr(reovim_state::typed_refs::win::GRID)
                    .cast::<crate::value::abi_types::ScreenGrid>())
                .chars
                .is_null()
                && !(win.read(reovim_state::typed_refs::win::FLOATING)
                    && !load::<bool>(w, crate::value::window::CONFIG_MOUSE))
            {
                *rowp = (*rowp
                    - load::<i32>(
                        w,
                        crate::value::window::WIN_GRIDVIEW
                            + core::mem::offset_of!(crate::value::abi_types::GridView, row),
                    ))
                .min(win.view_height() - 1);
                *colp = (*colp
                    - load::<i32>(
                        w,
                        crate::value::window::WIN_GRIDVIEW
                            + core::mem::offset_of!(crate::value::abi_types::GridView, col),
                    ))
                .min(win.view_width() - 1);
                return w;
            }
        } else if *gridp == 0 {
            let grid = crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_mouse_focus(*rowp, *colp);
            if grid == crate::startup::globals_retired::pum_grid.get().cast() {
                *gridp = (*grid).handle;
                *rowp -= (*grid).comp_row;
                *colp -= (*grid).comp_col;
                return ptr::null_mut();
            }
            let mut win = crate::value::window::host::firstwin_live();
            while let Some(w_live) = win {
                if w_live
                    .field_ptr(reovim_state::typed_refs::win::GRID)
                    .cast::<crate::value::abi_types::ScreenGrid>()
                    == grid
                {
                    let w = w_live.as_ptr();
                    *gridp = (*grid).handle;
                    *rowp -= w_live.row()
                        + load::<i32>(
                            w,
                            crate::value::window::WIN_GRIDVIEW
                                + core::mem::offset_of!(crate::value::abi_types::GridView, row),
                        );
                    *colp -= w_live.col()
                        + load::<i32>(
                            w,
                            crate::value::window::WIN_GRIDVIEW
                                + core::mem::offset_of!(crate::value::abi_types::GridView, col),
                        );
                    return w;
                }
                win = w_live.next();
            }
            *gridp = 1;
        }
        ptr::null_mut()
    }
}
fn inner(gridp: &mut i32, rowp: &mut i32, colp: &mut i32) -> *mut c_void {
    let grid = grid_window(gridp, rowp, colp);
    if !grid.is_null() {
        return grid;
    }
    if *gridp > 1 {
        return ptr::null_mut();
    }
    let mut frame = crate::value::window::host::topframe_live().expect("live topframe");
    let first_win = crate::value::window::host::firstwin_live().expect("live firstwin");
    *rowp -= first_win.row();
    while !frame.is_leaf() {
        let row_layout = frame.layout() == Some(reovim_state::typed_refs::FrameLayout::Row);
        frame = frame.child().expect("non-leaf frame child");
        while let Some(next_frame) = frame.next() {
            let width = frame.size(!row_layout);
            let coordinate = if row_layout { &mut *colp } else { &mut *rowp };
            if *coordinate < width {
                break;
            }
            *coordinate -= width;
            frame = next_frame;
        }
    }
    let candidate = frame.win().map_or(ptr::null_mut(), |w| w.as_ptr());
    let mut win = Some(first_win);
    while let Some(w) = win {
        if w.as_ptr() == candidate {
            *rowp -= w.bar_height();
            return w.as_ptr();
        }
        win = w.next();
    }
    ptr::null_mut()
}
/// Find the window containing `(grid, row, col)` in inner (grid-relative) coordinates.
///
/// # Safety
/// `grid`, `row`, and `col` must be valid writable `i32` pointers.
pub unsafe fn reovim_mouse_find_win_inner(
    grid: *mut i32,
    row: *mut i32,
    col: *mut i32,
) -> *mut c_void {
    // SAFETY: Caller guarantees `grid`, `row`, and `col` are valid non-aliasing writable pointers.
    unsafe { inner(&mut *grid, &mut *row, &mut *col) }
}

/// Find the window containing `(grid, row, col)` in outer (border-inclusive) coordinates.
pub fn reovim_mouse_find_win_outer(grid: &mut i32, row: &mut i32, col: &mut i32) -> *mut c_void {
    let w = inner(grid, row, col);
    if let Some(win) = reovim_state::typed_refs::WindowRef::from_raw(w) {
        *row += super::win_read(win, reovim_state::typed_refs::win::ROW_OFFSET);
        *col += super::win_read(win, reovim_state::typed_refs::win::COL_OFFSET);
    }
    w
}

#[inline(never)]
fn horizontal(left: i32) -> bool {
    let win = crate::value::window::host::curwin_live().expect("live curwin");
    let w = win.raw();
    if win.read(reovim_state::typed_refs::win::WRAP) != 0 || win.leftcol() == left {
        return false;
    }
    if !crate::input::state::reovim_virtual_active(w) && left > line_len(super::cursor_pos(w).line)
    {
        super::with_cursor_mut(w, |pos| {
            pos.line = longest();
            pos.col = 0;
        });
    }
    super::reovim_set_leftcol(left)
}
fn mouse_position(p: &mut Position) -> i32 {
    // SAFETY: Single-threaded editor runtime; mouse globals and window list are live.
    unsafe {
        let mut grid = reovim_base::editor_globals::mouse_grid();
        let mut row = reovim_base::editor_globals::mouse_row();
        let mut col = reovim_base::editor_globals::mouse_col();
        if row < 0 || col < 0 {
            return 0;
        }
        let w = inner(&mut grid, &mut row, &mut col);
        let Some(win) = reovim_state::typed_refs::LiveWindow::from_raw(w) else {
            return 0;
        };
        let wr = row;
        let wc = col;
        let past = reovim_mouse_comp_pos(w, &mut row, &mut col, &mut p.line);
        let offset = super::viewport::col_off(win.raw());
        if !past
            && *win.read(reovim_state::typed_refs::win::STATUSCOLUMN) != 0
            && (if win.read(reovim_state::typed_refs::win::RIGHTLEFT) != 0 {
                wc >= win.view_width() - offset
            } else {
                wc < offset
            })
        {
            return 0x1000;
        }
        let height = win.view_height();
        if wr >= height + win.status_height() {
            let bottom = crate::value::window::host::rows_val()
                - crate::value::window::host::command_height_val() as i32;
            return if reovim_base::editor_globals::mouse_grid() <= 1
                && reovim_base::editor_globals::mouse_row() < bottom
                && reovim_base::editor_globals::mouse_row()
                    >= bottom - crate::value::window::reovim_global_stl_height()
            {
                2
            } else {
                0
            };
        } else if wr >= height {
            return 2;
        }
        if wr < 0 && wr + win.bar_height() >= 0 {
            return 0x800;
        }
        if wc >= win.view_width() {
            return 4;
        }
        if Some(win.raw()) != crate::value::window::host::curwin_live().map(|cw| cw.raw()) || past {
            return 0;
        }
        p.col = reovim_vcol2col(w, p.line, col, &mut p.extra);
        1
    }
}
fn check_grid(col: &mut i32, flags: &mut i32) {
    // SAFETY: Single-threaded editor runtime; `curwin` and its grid are live.
    unsafe {
        let win = crate::value::window::host::curwin_live().expect("live curwin");
        let w = win.as_ptr();
        let mut g = reovim_base::editor_globals::mouse_grid();
        let mut r = reovim_base::editor_globals::mouse_row();
        let mut c = reovim_base::editor_globals::mouse_col();
        if inner(&mut g, &mut r, &mut c) != w
            || win.read(reovim_state::typed_refs::win::REDRAW_TYPE) != 0
        {
            return;
        }
        let mut sr = 0;
        let mut sc = 0;
        let grid = crate::upcalls_l6_grid::reovim_upcall_l6g_grid_adjust(
            win.field_ptr(reovim_state::typed_refs::win::GRIDVIEW)
                .cast(),
            &mut sr,
            &mut sc,
        );
        if (*grid).handle != g || (*grid).chars.is_null() {
            return;
        }
        r += sr;
        c += sc;
        if r < 0 || r >= (*grid).rows || c < 0 || c >= (*grid).cols {
            return;
        }
        let v = *(*grid)
            .vcols
            .add(*(*grid).line_offset.add(r as usize) + c as usize);
        if v >= 0 {
            *col = v;
        } else if v == -2 {
            *flags |= 0x400;
        } else if v == -3 {
            *flags |= 0x200;
        }
    }
}
/// Refresh cursor shape and mouse reporting state.
pub fn reovim_setmouse() {
    // SAFETY: Single-threaded editor runtime; UI cursor-shape and mouse upcalls are live.
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        crate::upcalls_l6_ui::reovim_upcall_l6u_check_mouse();
    }
}
/// Pure Safe Rust classification of mouse keycodes.
pub fn reovim_is_mouse_key(key: i32) -> bool {
    retired::reovim_mouse_keys.contains(&key)
}
/// Reset the main-thread drag window handle.
pub fn reovim_reset_dragwin() {
    with_mouse_state(MouseRuntimeState::reset_dragwin);
}

/// Populate the `getmousepos()` return dictionary.
///
/// # Safety
/// `ret` must point to a valid writable `Value` slot.
pub unsafe fn reovim_f_getmousepos(
    _args: *mut crate::value::Value,
    ret: *mut crate::value::Value,
    _data: *mut c_void,
) {
    // SAFETY: Caller guarantees `ret` is a valid writable `Value` and editor state is live.
    unsafe {
        let (mut r, mut c, mut g) = (
            reovim_base::editor_globals::mouse_row(),
            reovim_base::editor_globals::mouse_col(),
            reovim_base::editor_globals::mouse_grid(),
        );
        let (mut id, mut wr, mut wc, mut n, mut col, mut add) = (0, 0, 0, 0, 0, 0);
        crate::value::reovim_tv_dict_alloc_ret(ret);
        let d = (*ret).data.dict;
        for (key, value) in [
            (
                c"screenrow",
                i64::from(reovim_base::editor_globals::mouse_row()) + 1,
            ),
            (
                c"screencol",
                i64::from(reovim_base::editor_globals::mouse_col()) + 1,
            ),
        ] {
            crate::value::reovim_tv_dict_add_nr(
                d,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                value,
            );
        }
        let w = inner(&mut g, &mut r, &mut c);
        if let Some(win) = reovim_state::typed_refs::LiveWindow::from_raw(w) {
            let height = win.outer_height();
            if r < height + win.read(reovim_state::typed_refs::win::BORDER_ADJ)[2] {
                id = win.handle();
                wr = r + 1 + win.read(reovim_state::typed_refs::win::ROW_OFFSET);
                wc = c + 1 + win.read(reovim_state::typed_refs::win::COL_OFFSET);
                if r >= 0 && r < win.height() && c >= 0 && c < win.width() {
                    reovim_mouse_comp_pos(w, &mut r, &mut c, &mut n);
                    col = reovim_vcol2col(w, n, c, &mut add) + 1;
                }
            }
        }
        for (key, value) in [
            (c"winid", id),
            (c"winrow", wr),
            (c"wincol", wc),
            (c"line", n),
            (c"column", col),
            (c"coladd", add),
        ] {
            crate::value::reovim_tv_dict_add_nr(
                d,
                key.as_ptr().cast(),
                key.to_bytes().len(),
                i64::from(value),
            );
        }
    }
}

pub use reovim_mouse_find_win_inner as mouse_find_win_inner;
pub(crate) use reovim_setmouse as setmouse;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_runtime_state_click_gate_release_and_no_move() {
        let mut s = MouseRuntimeState::new();
        // Release or drag without prior click is ignored.
        assert_eq!(s.begin_click_or_release(false, false), ClickGate::Ignore);
        assert_eq!(s.begin_click_or_release(false, true), ClickGate::Ignore);

        // Click arms the gate, drag proceeds, release clears it.
        assert_eq!(s.begin_click_or_release(true, false), ClickGate::Proceed);
        assert!(s.got_click);
        assert_eq!(s.begin_click_or_release(false, true), ClickGate::Proceed);
        assert_eq!(s.begin_click_or_release(false, false), ClickGate::Proceed);
        assert!(!s.got_click);

        // Tab-line click suppresses release.
        assert_eq!(s.begin_click_or_release(true, false), ClickGate::Proceed);
        s.in_tab_line = true;
        assert_eq!(s.begin_click_or_release(false, false), ClickGate::Ignore);
        assert!(!s.in_tab_line);
        assert!(!s.got_click);

        // Release with non-null dragwin and dragged == 0 strips flags 1 | 4.
        s.dragwin = core::ptr::dangling_mut();
        s.jump.dragged = 0;
        assert_eq!(s.finish_release_flags(0x20 | 1 | 4 | 8), 0x20 | 8);
        assert!(s.dragwin.is_null());

        // `no_move_result` priority order.
        s.jump.statuscolumn = true;
        assert_eq!(s.jump.no_move_result(), Some(8 | 0x1000));
        s.jump.winbar = true;
        assert_eq!(s.jump.no_move_result(), Some(8 | 0x800));
        s.jump.separator_offset = 1;
        assert_eq!(s.jump.no_move_result(), Some(4));
        s.jump.status_offset = 1;
        assert_eq!(s.jump.no_move_result(), Some(2));
    }

    #[test]
    fn class_distinguishes_whitespace_word_operators_and_ascii() {
        // Mark ASCII letters/digits/underscore (`a`-`z`, `A`-`Z`, `0`-`9`, `_`) as word chars.
        let mut chartab = [0u64; 4];
        for b in (b'a'..=b'z')
            .chain(b'A'..=b'Z')
            .chain(b'0'..=b'9')
            .chain(*b"_")
        {
            chartab[(b >> 6) as usize] |= 1u64 << (b & 63);
        }

        assert_eq!(class(b"", &chartab), 0);
        assert_eq!(class(b" ", &chartab), 0);
        assert_eq!(class(b"\t", &chartab), 0);
        assert_eq!(class(b"abc", &chartab), 2);
        assert_eq!(class(b"_0", &chartab), 2);
        assert_eq!(class(b"+=", &chartab), 1);
        assert_eq!(class(b"(", &chartab), i32::from(b'('));
    }
}
