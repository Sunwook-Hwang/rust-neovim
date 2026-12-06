//! Layer composition borrows native grids and keeps their event order.
use crate::decoration::ApiString;
use crate::ui::RemoteUi;
use core::ptr;
use reovim_state::typed_refs::{WindowRef, win as win_fields};
pub(crate) mod retired;
pub use crate::value::abi_types::ScreenGrid as Grid;
#[repr(C)]
pub struct Layers {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut *mut Grid,
}
pub struct Compositor;

impl Compositor {
    #[inline(always)]
    pub(crate) fn layers(&self) -> *mut Layers {
        retired::layers.get()
    }
    #[inline(always)]
    pub(crate) fn current(&self) -> *mut *mut Grid {
        retired::curgrid.get()
    }
    #[inline(always)]
    pub(crate) fn default_grid(&self) -> *mut Grid {
        crate::startup::globals_retired::default_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid(&self) -> *mut Grid {
        crate::startup::globals_retired::msg_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn composed_uis(&self) -> *mut i32 {
        retired::composed_uis.get()
    }
    #[inline(always)]
    pub(crate) fn screen_valid(&self) -> *mut bool {
        retired::valid_screen.get()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *mut i32 {
        retired::msg_current_row.get()
    }
    #[inline(always)]
    pub(crate) fn message_scrolled(&self) -> *mut bool {
        retired::msg_was_scrolled.get()
    }
    #[inline(always)]
    pub(crate) fn separator_row(&self) -> *mut i32 {
        retired::msg_sep_row.get()
    }
    #[inline(always)]
    pub(crate) fn separator_char(&self) -> *mut u32 {
        retired::msg_sep_char.get()
    }
    #[inline(always)]
    pub(crate) fn buffer_size(&self) -> *mut usize {
        retired::bufsize.get()
    }
    #[inline(always)]
    pub(crate) fn chars(&self) -> *mut *mut u32 {
        retired::linebuf.get()
    }
    #[inline(always)]
    pub(crate) fn attrs(&self) -> *mut *mut i32 {
        retired::attrbuf.get()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        crate::startup::globals_retired::Rows
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        crate::startup::globals_retired::Columns
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn debug_flags(&self) -> *const u32 {
        crate::startup::globals_retired::rdb_flags
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn write_delay(&self) -> *const i64 {
        crate::startup::globals_retired::p_wd
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn debug_normal(&self) -> *const i32 {
        retired::dbghl_normal.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn debug_clear(&self) -> *const i32 {
        retired::dbghl_clear.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn debug_composed(&self) -> *const i32 {
        retired::dbghl_composed.get().cast_const()
    }
    #[inline(always)]
    pub(crate) fn debug_recompose(&self) -> *const i32 {
        retired::dbghl_recompose.get().cast_const()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GridRect {
    row: i32,
    col: i32,
    rows: i32,
    cols: i32,
}

impl GridRect {
    #[inline]
    const fn new(row: i32, col: i32, rows: i32, cols: i32) -> Self {
        Self {
            row,
            col,
            rows,
            cols,
        }
    }

    #[inline]
    fn contains(self, row: i32, col: i32) -> bool {
        row >= self.row
            && row < self.row + self.rows
            && col >= self.col
            && col < self.col + self.cols
    }

    #[inline]
    fn intersect(self, other: Self) -> (i64, i64, i64, i64) {
        (
            self.row.max(other.row) as i64,
            (self.row + self.rows).min(other.row + other.rows) as i64,
            self.col.max(other.col) as i64,
            (self.col + self.cols).min(other.col + other.cols) as i64,
        )
    }

    /// Returns up to 4 exposed strips when a grid moves from `old` to `new`:
    /// `[top, left_if_shifted_right, right_if_shifted_left, bottom]`.
    fn exposed_strips_on_move(old: Self, new: Self) -> [Option<(i64, i64, i64, i64)>; 4] {
        let overlap_top = new.row.max(old.row) as i64;
        let overlap_bot = (new.row + new.rows).min(old.row + old.rows) as i64;
        let top = Some((
            old.row as i64,
            new.row as i64,
            old.col as i64,
            (old.col + old.cols) as i64,
        ));
        let left = (old.col < new.col).then_some((
            overlap_top,
            overlap_bot,
            old.col as i64,
            new.col as i64,
        ));
        let right = (new.col + new.cols < old.col + old.cols).then_some((
            overlap_top,
            overlap_bot,
            (new.col + new.cols) as i64,
            (old.col + old.cols) as i64,
        ));
        let bottom = Some((
            (new.row + new.rows) as i64,
            (old.row + old.rows) as i64,
            old.col as i64,
            (old.col + old.cols) as i64,
        ));
        [top, left, right, bottom]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineComposeRange {
    start: i64,
    end: i64,
    skip_start: i64,
    skip_end: i64,
}

fn compute_line_compose_range(
    start: i64,
    end: i64,
    default_cols: i64,
    flags: i32,
) -> LineComposeRange {
    let mut start = start.max(0);
    let mut end = end;
    let mut skip_start = 0;
    let mut skip_end = 0;
    if start > 0 && (flags & 2) != 0 {
        start -= 1;
        skip_start = 1;
    }
    if end < default_cols && (flags & 2) != 0 {
        end += 1;
        skip_end = 1;
    }
    LineComposeRange {
        start,
        end,
        skip_start,
        skip_end,
    }
}

fn layer_covers_row(
    comp_row: i32,
    rows: i32,
    comp_height: i32,
    comp_disabled: bool,
    row: i64,
) -> bool {
    let height = rows.min(comp_height);
    !comp_disabled && comp_row as i64 <= row && row < (comp_row + height) as i64
}

fn sanitize_line_attrs(attrs: &mut [i32], fail_on_invalid: bool) -> bool {
    for attr in attrs.iter_mut() {
        if *attr < 0 {
            if fail_on_invalid {
                return true;
            }
            *attr = 0;
        }
    }
    false
}

fn clear_wrap_flag(
    flags: i32,
    is_default_grid: bool,
    comp_col: i32,
    grid_cols: i32,
    screen_cols: i32,
) -> i32 {
    if is_default_grid || (comp_col == 0 && grid_cols == screen_cols) {
        flags
    } else {
        flags & !1
    }
}

fn is_covered_above(
    layer_count: usize,
    cur_comp_index: usize,
    top_is_msg: bool,
    row: i32,
    msg_row: i32,
    msg_scrolled: bool,
) -> bool {
    let above_message = top_is_msg && row < msg_row - i32::from(msg_scrolled);
    layer_count - usize::from(above_message) > cur_comp_index + 1
}

fn debug_delay_ms(lines: i64, write_delay: i64) -> u64 {
    (lines.clamp(1, 5) as u64).wrapping_mul(write_delay.unsigned_abs())
}

fn clamp_raw_line_cols(start: i64, end: i64, max_cols: i64) -> Option<(i64, i64)> {
    if start >= max_cols {
        return None;
    }
    Some((end.min(max_cols), max_cols))
}

fn scroll_recompose_rows(top: i64, bottom: i64, rows: i64) -> core::ops::Range<i32> {
    let start = (top + (-rows).max(0)) as i32;
    let end = (bottom - rows.max(0)) as i32;
    start..end
}

unsafe fn layer(h: &Compositor, i: usize) -> *mut Grid {
    // SAFETY: Caller ensures `i < (*h.layers()).size` and `items` is live.
    unsafe { *(*h.layers()).items.add(i) }
}
unsafe fn should_draw(h: &Compositor) -> bool {
    // SAFETY: Native compositor globals are initialized.
    unsafe { *h.composed_uis() != 0 && *h.screen_valid() }
}
unsafe fn set_grid(h: &Compositor, handle: i32) -> bool {
    unsafe {
        if (**h.current()).handle == handle {
            return true;
        }
        for i in 0..(*h.layers()).size {
            let grid = layer(h, i);
            if (*grid).handle == handle {
                *h.current() = grid;
                return true;
            }
        }
        false
    }
}
unsafe fn debug_delay(h: &Compositor, lines: i64) {
    // SAFETY: Native UI flush and write-delay global are live.
    unsafe {
        retired::ui_call_flush();
        crate::os_time::entry_os_sleep(debug_delay_ms(lines, *h.write_delay()));
    }
}
unsafe fn compose_debug(
    h: &Compositor,
    start_row: i64,
    end_row: i64,
    start: i64,
    end: i64,
    syntax: i32,
    delay: bool,
) {
    unsafe {
        if (*h.debug_flags() & retired::RDB_COMPOSITOR) == 0 || start >= end {
            return;
        }
        let end_row = end_row.min((*h.default_grid()).rows as i64);
        let end = end.min((*h.default_grid()).cols as i64);
        let attr = crate::highlight_group::boundary::reovim_group_syn_id2attr(syntax);
        if delay {
            debug_delay(h, end_row - start_row);
        }
        let mut row = start_row as i32;
        while (row as i64) < end_row {
            retired::ui_composed_call_raw_line(
                1,
                row as i64,
                start,
                start,
                end,
                attr as i64,
                0,
                *h.chars(),
                *h.attrs(),
            );
            row += 1;
        }
        if delay {
            debug_delay(h, end_row - start_row);
        }
    }
}
unsafe fn compose_line(h: &Compositor, row: i64, start: i64, end: i64, mut flags: i32) {
    // SAFETY: Compositor grids, layers, and line/attr scratch buffers are live and sized for `default_grid`.
    unsafe {
        let range = compute_line_compose_range(start, end, (*h.default_grid()).cols as i64, flags);
        let start = range.start;
        let end = range.end;
        let mut skip_start = range.skip_start;
        let mut skip_end = range.skip_end;
        let mut col = start as i32;
        let mut grid: *mut Grid = ptr::null_mut();
        let off = (*(*h.default_grid()).line_offset.add(row as usize)).wrapping_add(start as usize);
        let bg_chars = (*h.default_grid()).chars.add(off);
        let bg_attrs = (*h.default_grid()).attrs.add(off);
        while (col as i64) < end {
            let mut until = 0;
            for i in 0..(*h.layers()).size {
                let g = layer(h, i);
                let width = (*g).cols.min((*g).comp_width);
                if !layer_covers_row(
                    (*g).comp_row,
                    (*g).rows,
                    (*g).comp_height,
                    (*g).comp_disabled,
                    row,
                ) {
                    continue;
                }
                if (*g).comp_col <= col && col < (*g).comp_col + width {
                    grid = g;
                    until = (*g).comp_col + width;
                } else if (*g).comp_col > col {
                    until = until.min((*g).comp_col);
                }
            }
            until = until.min(end as i32);
            debug_assert!(!grid.is_null() && until > col && until <= (*h.default_grid()).cols);
            let n = (until - col) as usize;
            let output = (col as i64 - start) as usize;
            if row == *h.separator_row() as i64
                && (*grid).comp_index <= (*h.message_grid()).comp_index
            {
                grid = h.message_grid();
                let attr = retired::reovim_compositor_separator_highlight();
                for i in output..output + n {
                    (*h.chars()).add(i).write(*h.separator_char());
                    (*h.attrs()).add(i).write(attr);
                }
            } else {
                let offset = (*(*grid)
                    .line_offset
                    .add((row - (*grid).comp_row as i64) as usize))
                .wrapping_add((col - (*grid).comp_col) as usize);
                ptr::copy_nonoverlapping((*grid).chars.add(offset), (*h.chars()).add(output), n);
                ptr::copy_nonoverlapping((*grid).attrs.add(offset), (*h.attrs()).add(output), n);
                if (*grid).comp_col + (*grid).cols > until && *(*grid).chars.add(offset + n) == 0 {
                    *(*h.chars()).add((until as i64 - 1 - start) as usize) = retired::SPACE;
                    if col as i64 == start && n == 1 {
                        skip_start = 0;
                    }
                }
            }
            if (*grid).blending {
                let mut i = output;
                while i < (until as i64 - start) as usize {
                    let mut width = 1;
                    let cell = *(*h.chars()).add(i);
                    let mut thru = (cell == retired::SPACE || cell == retired::BRAILLE_SPACE)
                        && *bg_chars.add(i) != 0;
                    if i + 1 < (end - start) as usize && *bg_chars.add(i + 1) == 0 {
                        width = 2;
                        let next = *(*h.chars()).add(i + 1);
                        thru &= next == retired::SPACE || next == retired::BRAILLE_SPACE;
                    }
                    *(*h.attrs()).add(i) = crate::highlight::core::hl_blend_attrs(
                        *bg_attrs.add(i),
                        *(*h.attrs()).add(i),
                        &mut thru,
                    );
                    if width == 2 {
                        *(*h.attrs()).add(i + 1) = crate::highlight::core::hl_blend_attrs(
                            *bg_attrs.add(i + 1),
                            *(*h.attrs()).add(i + 1),
                            &mut thru,
                        );
                    }
                    if thru {
                        ptr::copy_nonoverlapping(bg_chars.add(i), (*h.chars()).add(i), width);
                    }
                    i += width;
                }
            }
            if *(*h.chars()).add(output) == 0 {
                *(*h.chars()).add(output) = retired::SPACE;
                if col as i64 == end - 1 {
                    skip_end = 0;
                }
            } else if col as i64 == start && n > 1 && *(*h.chars()).add(1) == 0 {
                skip_start = 0;
            }
            col = until;
        }
        if *(*h.chars()).add((end - start - 1) as usize) == 0 {
            skip_end = 0;
        }
        retired::reovim_compositor_check_size(row, end);
        flags = if grid.is_null() {
            flags & !1
        } else {
            clear_wrap_flag(
                flags,
                grid == h.default_grid(),
                (*grid).comp_col,
                (*grid).cols,
                *h.columns(),
            )
        };
        let attr_len = (end - skip_end - start - skip_start).max(0) as usize;
        let attr_slice =
            core::slice::from_raw_parts_mut((*h.attrs()).add(skip_start as usize), attr_len);
        if sanitize_line_attrs(attr_slice, (*h.debug_flags() & retired::RDB_INVALID) != 0) {
            std::process::abort();
        }
        retired::ui_composed_call_raw_line(
            1,
            row,
            start + skip_start,
            end - skip_end,
            end - skip_end,
            0,
            flags,
            (*h.chars()).add(skip_start as usize),
            (*h.attrs()).add(skip_start as usize),
        );
    }
}
unsafe fn compose_area(h: &Compositor, start_row: i64, end_row: i64, start: i64, end: i64) {
    unsafe {
        compose_debug(
            h,
            start_row,
            end_row,
            start,
            end,
            *h.debug_recompose(),
            true,
        );
        let end_row = end_row.min((*h.default_grid()).rows as i64);
        let end = end.min((*h.default_grid()).cols as i64);
        if end <= start {
            return;
        }
        let mut row = start_row as i32;
        while (row as i64) < end_row {
            compose_line(h, row as i64, start, end, 2);
            row += 1;
        }
    }
}
unsafe fn compose_grid(h: &Compositor, grid: *mut Grid) {
    unsafe {
        if should_draw(h) {
            compose_area(
                h,
                (*grid).comp_row as i64,
                ((*grid).comp_row + (*grid).rows) as i64,
                (*grid).comp_col as i64,
                ((*grid).comp_col + (*grid).cols) as i64,
            );
        }
    }
}
unsafe fn covered_above(h: &Compositor, row: i32) -> bool {
    // SAFETY: Compositor layers, current grid, and message grid state are initialized.
    unsafe {
        let count = (*h.layers()).size;
        is_covered_above(
            count,
            (**h.current()).comp_index,
            layer(h, count - 1) == h.message_grid(),
            row,
            *h.message_row(),
            *h.message_scrolled(),
        )
    }
}
unsafe fn raise_grid(h: &Compositor, grid: *mut Grid, index: usize) {
    // SAFETY: `grid` is in `layers` at `old <= index < layers.size`.
    unsafe {
        let old = (*grid).comp_index;
        for i in old..index {
            let moved = layer(h, i + 1);
            *(*h.layers()).items.add(i) = moved;
            (*moved).comp_index = i;
            (*moved).pending_comp_index_update = true;
        }
        *(*h.layers()).items.add(index) = grid;
        (*grid).comp_index = index;
        (*grid).pending_comp_index_update = true;
        let grid_rect = GridRect::new(
            (*grid).comp_row,
            (*grid).comp_col,
            (*grid).rows,
            (*grid).cols,
        );
        for i in old..index {
            let other = layer(h, i);
            let other_rect = GridRect::new(
                (*other).comp_row,
                (*other).comp_col,
                (*other).rows,
                (*other).cols,
            );
            let (sr, er, sc, ec) = grid_rect.intersect(other_rect);
            compose_area(h, sr, er, sc, ec);
        }
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native compositor state is live; arguments obey the native UI contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            unsafe { let $h = &Compositor; $body }
        }
    };
}
macro_rules! internal {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native compositor state is live; arguments obey the native UI contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            unsafe { let $h = &Compositor; $body }
        }
    };
}
internal!(reovim_ui_comp_detach, (ui: *mut RemoteUi) -> (), h, {
    *h.composed_uis() -= 1;
    if *h.composed_uis() == 0 {
        crate::allocation::reovim_xfree((*h.chars()).cast()); *h.chars() = ptr::null_mut();
        crate::allocation::reovim_xfree((*h.attrs()).cast()); *h.attrs() = ptr::null_mut();
        *h.buffer_size() = 0;
    }
    (*ui).composed = false;
});
internal!(reovim_ui_comp_layers_adjust, (index: usize, raise: bool) -> (), h, {
    let mut index = index;
    let size = (*h.layers()).size;
    let grid = layer(h, index);
    if raise {
        while index < size - 1 && (*grid).zindex > (*layer(h, index + 1)).zindex {
            let moved = layer(h, index + 1); *(*h.layers()).items.add(index) = moved;
            (*moved).comp_index = index; (*moved).pending_comp_index_update = true; index += 1;
        }
    } else {
        while index > 0 && (*grid).zindex < (*layer(h, index - 1)).zindex {
            let moved = layer(h, index - 1); *(*h.layers()).items.add(index) = moved;
            (*moved).comp_index = index; (*moved).pending_comp_index_update = true; index -= 1;
        }
    }
    *(*h.layers()).items.add(index) = grid; (*grid).comp_index = index; (*grid).pending_comp_index_update = true;
});
internal!(reovim_ui_comp_put_grid, (grid: *mut Grid, row: i32, col: i32, height: i32, width: i32, valid: bool, on_top: bool) -> bool, h, {
    (*grid).pending_comp_index_update = true;
    let moved;
    if (*grid).comp_index != 0 {
        moved = row != (*grid).comp_row || col != (*grid).comp_col;
        if should_draw(h) {
            (*grid).comp_disabled = true;
            let old = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).comp_height, (*grid).comp_width);
            let new = GridRect::new(row, col, height, width);
            for strip in GridRect::exposed_strips_on_move(old, new).into_iter().flatten() {
                compose_area(h, strip.0, strip.1, strip.2, strip.3);
            }
            (*grid).comp_disabled = false;
        }
        (*grid).comp_row = row; (*grid).comp_col = col;
    } else {
        moved = true;
        debug_assert!((0..(*h.layers()).size).all(|i| layer(h, i) != grid));
        let mut index = (*h.layers()).size;
        while index > 0 && (*layer(h, index - 1)).zindex > (*grid).zindex { index -= 1; }
        let win = *crate::value::window::host::current_win();
        if !win.is_null() && layer(h, index - 1) == win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>() && (*layer(h, index - 1)).zindex == (*grid).zindex && !on_top { index -= 1; }
        retired::reovim_compositor_reserve((*h.layers()).size + 1);
        (*h.layers()).size += 1;
        for i in (index + 1..(*h.layers()).size).rev() {
            let moved = layer(h, i - 1); *(*h.layers()).items.add(i) = moved;
            (*moved).comp_index = i; (*moved).pending_comp_index_update = true;
        }
        *(*h.layers()).items.add(index) = grid;
        (*grid).comp_row = row; (*grid).comp_col = col; (*grid).comp_index = index; (*grid).pending_comp_index_update = true;
    }
    (*grid).comp_height = height; (*grid).comp_width = width;
    if moved && valid && should_draw(h) { compose_area(h, (*grid).comp_row as i64, ((*grid).comp_row + (*grid).rows) as i64, (*grid).comp_col as i64, ((*grid).comp_col + (*grid).cols) as i64); }
    moved
});
internal!(reovim_ui_comp_remove_grid, (grid: *mut Grid) -> (), h, {
    debug_assert!(grid != h.default_grid());
    if (*grid).comp_index == 0 { return; }
    if *h.current() == grid { *h.current() = h.default_grid(); }
    for i in (*grid).comp_index..(*h.layers()).size - 1 {
        let moved = layer(h, i + 1); *(*h.layers()).items.add(i) = moved;
        (*moved).comp_index = i; (*moved).pending_comp_index_update = true;
    }
    (*h.layers()).size -= 1; (*grid).comp_index = 0; (*grid).pending_comp_index_update = true;
    compose_grid(h, grid);
});
internal!(reovim_ui_comp_set_grid, (handle: i32) -> bool, h, { set_grid(h, handle) });
internal!(reovim_ui_comp_raise_grid, (grid: *mut Grid, index: usize) -> (), h, { raise_grid(h, grid, index); });
internal!(reovim_ui_comp_grid_cursor_goto, (handle: i64, row: i64, col: i64) -> (), h, {
    if !set_grid(h, handle as i32) { return; }
    let grid = *h.current();
    let row = (*grid).comp_row + row as i32;
    let col = (*grid).comp_col + col as i32;
    if grid != h.default_grid() {
        let mut index = (*h.layers()).size - 1;
        while index > 1 && (*layer(h, index)).zindex > (*grid).zindex { index -= 1; }
        if (*grid).comp_index < index { raise_grid(h, grid, index); }
    }
    if col >= (*h.default_grid()).cols || row >= (*h.default_grid()).rows { return; }
    retired::ui_composed_call_grid_cursor_goto(1, row as i64, col as i64);
});
internal!(reovim_ui_comp_mouse_focus, (row: i32, col: i32) -> *mut Grid, h, {
    for i in (1..(*h.layers()).size).rev() {
        let grid = layer(h, i);
        let rect = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).rows, (*grid).cols);
        if (*grid).mouse_enabled && rect.contains(row, col) { return grid; }
    }
    if crate::ui::reovim_ui_has(6) {
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            let win_ref = WindowRef::from_raw_unchecked(win);
            let grid = win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>();
            let rect = GridRect::new(win_ref.read(win_fields::ROW), win_ref.read(win_fields::COL), (*grid).rows, (*grid).cols);
            if (*grid).mouse_enabled && rect.contains(row, col) { return grid; }
            win = win_ref.read(win_fields::NEXT).cast();
        }
    }
    ptr::null_mut()
});
internal!(reovim_ui_comp_get_grid_at_coord, (row: i32, col: i32) -> *mut Grid, h, {
    for i in (1..(*h.layers()).size).rev() {
        let grid = layer(h, i);
        let rect = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).rows, (*grid).cols);
        if rect.contains(row, col) { return grid; }
    }
    let mut win = *crate::value::window::host::first_win();
    while !win.is_null() {
        let win_ref = WindowRef::from_raw_unchecked(win);
        let grid = win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>();
        let rect = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).rows, (*grid).cols);
        if rect.contains(row, col) && !win_ref.read(win_fields::HIDE) { return grid; }
        win = win_ref.read(win_fields::NEXT).cast();
    }
    h.default_grid()
});
export!(reovim_compose_line, (row: i64, start: i64, end: i64, flags: i32) -> (), h, { compose_line(h, row, start, end, flags); });
export!(reovim_compose_debug, (start_row: i64, end_row: i64, start: i64, end: i64, syntax: i32, delay: bool) -> (), h, { compose_debug(h, start_row, end_row, start, end, syntax, delay); });
internal!(reovim_compose_area, (start_row: i64, end_row: i64, start: i64, end: i64) -> (), h, { compose_area(h, start_row, end_row, start, end); });
internal!(reovim_ui_comp_raw_line, (handle: i64, row: i64, start: i64, end: i64, clear: i64, attr: i64, flags: i32, chars: *const u32, attrs: *const i32) -> (), h, {
    if !should_draw(h) || !set_grid(h, handle as i32) { return; }
    let (mut row, mut start, mut end, mut clear, mut flags) = (row, start, end, clear, flags);
    row += (**h.current()).comp_row as i64; start += (**h.current()).comp_col as i64;
    end += (**h.current()).comp_col as i64; clear += (**h.current()).comp_col as i64;
    if *h.current() != h.default_grid() { flags &= !1; }
    debug_assert!(end <= clear);
    if row >= (*h.default_grid()).rows as i64 { retired::reovim_compositor_invalid_position(true, row, handle); return; }
    if clear > (*h.default_grid()).cols as i64 {
        retired::reovim_compositor_invalid_position(false, clear, handle);
        let Some((clamped_end, clamped_clear)) =
            clamp_raw_line_cols(start, end, (*h.default_grid()).cols as i64)
        else {
            return;
        };
        end = clamped_end;
        clear = clamped_clear;
    }
    if (flags & 2) != 0 || covered_above(h, row as i32) || (**h.current()).blending {
        compose_debug(h, row, row + 1, start, clear, *h.debug_composed(), true);
        compose_line(h, row, start, clear, flags);
    } else {
        compose_debug(h, row, row + 1, start, end, *h.debug_normal(), end >= clear);
        compose_debug(h, row, row + 1, end, clear, *h.debug_clear(), true);
        debug_assert!((0..(end - start) as usize).all(|i| *attrs.add(i) >= 0));
        retired::ui_composed_call_raw_line(1, row, start, end, clear, attr, flags, chars, attrs);
    }
});
internal!(reovim_ui_comp_set_screen_valid, (valid: bool) -> bool, h, {
    let previous = *h.screen_valid(); *h.screen_valid() = valid;
    if !valid { *h.separator_row() = -1; }
    previous
});
internal!(reovim_ui_comp_msg_set_pos, (_grid: i64, row: i64, scrolled: bool, separator: ApiString, _zindex: i64, _compindex: i64) -> (), h, {
    (*h.message_grid()).pending_comp_index_update = true; (*h.message_grid()).comp_row = row as i32;
    if scrolled && row > 0 {
        *h.separator_row() = row as i32 - 1;
        if !separator.data.is_null() { *h.separator_char() = crate::grid::controller::schar_from_buf(separator.data, separator.size, &crate::grid::controller::GridCtl); }
    } else { *h.separator_row() = -1; }
    if row > *h.message_row() as i64 && should_draw(h) {
        compose_area(h, (*h.message_row() - 1).max(0) as i64, row, 0, (*h.default_grid()).cols as i64);
    } else if row < *h.message_row() as i64 && should_draw(h) && (*h.message_row() < *h.rows() || (scrolled && !*h.message_scrolled())) {
        let delta = *h.message_row() - row as i32;
        if (*h.message_grid()).blending { compose_area(h, (row as i32 - i32::from(scrolled)).max(0) as i64, (*h.rows() - delta) as i64, 0, *h.columns() as i64); }
        else {
            let first = (row as i32 - i32::from(*h.message_scrolled())).max(0);
            retired::ui_composed_call_grid_scroll(1, first as i64, *h.rows() as i64, 0, *h.columns() as i64, delta as i64, 0);
            if scrolled && !*h.message_scrolled() && row > 0 { compose_area(h, row - 1, row, 0, *h.columns() as i64); }
        }
    }
    *h.message_row() = row as i32; *h.message_scrolled() = scrolled;
});
internal!(reovim_ui_comp_grid_scroll, (handle: i64, top: i64, bottom: i64, left: i64, right: i64, rows: i64, cols: i64) -> (), h, {
    if !should_draw(h) || !set_grid(h, handle as i32) { return; }
    let (mut top, mut bottom, mut left, mut right) = (top, bottom, left, right);
    top += (**h.current()).comp_row as i64; bottom += (**h.current()).comp_row as i64;
    left += (**h.current()).comp_col as i64; right += (**h.current()).comp_col as i64;
    if covered_above(h, (bottom - rows.max(0)) as i32) || (**h.current()).blending {
        compose_debug(h, top, bottom, left, right, *h.debug_recompose(), true);
        for row in scroll_recompose_rows(top, bottom, rows) {
            let grid = *h.current();
            let offset = (*(*grid).line_offset.add((row - (*grid).comp_row) as usize)).wrapping_add(left as usize).wrapping_sub((*grid).comp_col as usize);
            if *(*grid).attrs.add(offset) >= 0 { compose_line(h, row as i64, left, right, 0); }
        }
    } else {
        retired::ui_composed_call_grid_scroll(1, top, bottom, left, right, rows, cols);
        if (*h.debug_flags() & retired::RDB_COMPOSITOR) != 0 { debug_delay(h, 2); }
    }
});
internal!(reovim_ui_comp_grid_resize, (handle: i64, width: i64, height: i64) -> (), h, {
    if handle == 1 {
        retired::ui_composed_call_grid_resize(1, width, height); retired::reovim_compositor_resized(width as i32, height as i32);
        let size = width as usize;
        if *h.buffer_size() != size {
            crate::allocation::reovim_xfree((*h.chars()).cast()); crate::allocation::reovim_xfree((*h.attrs()).cast());
            *h.chars() = crate::allocation::reovim_xmalloc(size.wrapping_mul(core::mem::size_of::<u32>())).cast();
            *h.attrs() = crate::allocation::reovim_xmalloc(size.wrapping_mul(core::mem::size_of::<i32>())).cast();
            *h.buffer_size() = size;
        }
    }
});
// Support bodies share the same kernels without adding to the original-function count.
internal!(reovim_ui_comp_compose_grid, (grid: *mut Grid) -> (), h, { compose_grid(h, grid); });
internal!(reovim_curgrid_covered_above, (row: i32) -> bool, h, { covered_above(h, row) });
internal!(reovim_debug_delay, (lines: i64) -> (), h, { debug_delay(h, lines); });

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
pub unsafe extern "C" fn reovim_render_layout_grid(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<Grid>(),
        core::mem::align_of::<Grid>(),
        core::mem::offset_of!(Grid, handle),
        core::mem::offset_of!(Grid, chars),
        core::mem::offset_of!(Grid, attrs),
        core::mem::offset_of!(Grid, vcols),
        core::mem::offset_of!(Grid, line_offset),
        core::mem::offset_of!(Grid, dirty_col),
        core::mem::offset_of!(Grid, rows),
        core::mem::offset_of!(Grid, cols),
        core::mem::offset_of!(Grid, valid),
        core::mem::offset_of!(Grid, throttled),
        core::mem::offset_of!(Grid, blending),
        core::mem::offset_of!(Grid, mouse_enabled),
        core::mem::offset_of!(Grid, zindex),
        core::mem::offset_of!(Grid, comp_row),
        core::mem::offset_of!(Grid, comp_col),
        core::mem::offset_of!(Grid, comp_width),
        core::mem::offset_of!(Grid, comp_height),
        core::mem::offset_of!(Grid, comp_index),
        core::mem::offset_of!(Grid, comp_disabled),
        core::mem::offset_of!(Grid, pending_comp_index_update),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
export!(reovim_ui_comp_init, () -> (), h, {
 let size=(*h.layers()).size;retired::reovim_compositor_reserve(size+1);*(*h.layers()).items.add(size)=h.default_grid();(*h.layers()).size=size+1;*h.current()=h.default_grid();
});
export!(reovim_ui_comp_free_all_mem, () -> (), h, { crate::allocation::reovim_xfree((*h.layers()).items.cast());crate::allocation::reovim_xfree((*h.chars()).cast());crate::allocation::reovim_xfree((*h.attrs()).cast()); });
export!(reovim_ui_comp_attach, (ui:*mut RemoteUi) -> (), h, { *h.composed_uis()+=1;(*ui).composed=true; });
export!(reovim_ui_comp_should_draw, () -> bool, h, { should_draw(h) });
/// # Safety
/// Hosts reference live compositor and group storage.
pub unsafe extern "C" fn reovim_ui_comp_syn_init() {
    unsafe {
        let h = &Compositor;
        for (name, dest) in [
            (c"RedrawDebugNormal", h.debug_normal()),
            (c"RedrawDebugClear", h.debug_clear()),
            (c"RedrawDebugComposed", h.debug_composed()),
            (c"RedrawDebugRecompose", h.debug_recompose()),
        ] {
            *dest.cast_mut() = crate::highlight_group::reovim_syn_check_group(
                name.as_ptr().cast(),
                name.to_bytes().len(),
            );
        }
    }
}

pub(crate) unsafe fn ui_comp_syn_init() {
    // SAFETY: Native compositor and highlight group storage are live.
    unsafe { reovim_ui_comp_syn_init() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_rect_contains_boundaries() {
        let r = GridRect::new(2, 5, 4, 10);
        assert!(r.contains(2, 5));
        assert!(r.contains(5, 14));
        assert!(!r.contains(1, 5));
        assert!(!r.contains(6, 5));
        assert!(!r.contains(2, 4));
        assert!(!r.contains(2, 15));
    }

    #[test]
    fn grid_rect_intersect_and_exposed_strips() {
        let old = GridRect::new(2, 4, 6, 10);
        let new = GridRect::new(4, 6, 4, 6);
        assert_eq!(old.intersect(new), (4, 8, 6, 12));
        let strips = GridRect::exposed_strips_on_move(old, new);
        assert_eq!(strips[0], Some((2, 4, 4, 14)));
        assert_eq!(strips[1], Some((4, 8, 4, 6)));
        assert_eq!(strips[2], Some((4, 8, 12, 14)));
        assert_eq!(strips[3], Some((8, 8, 4, 14)));
    }

    #[test]
    fn compute_line_compose_range_expands_only_with_flag() {
        let expanded = compute_line_compose_range(2, 8, 20, 2);
        assert_eq!(
            expanded,
            LineComposeRange {
                start: 1,
                end: 9,
                skip_start: 1,
                skip_end: 1
            }
        );
        let edge = compute_line_compose_range(-3, 20, 20, 2);
        assert_eq!(
            edge,
            LineComposeRange {
                start: 0,
                end: 20,
                skip_start: 0,
                skip_end: 0
            }
        );
        let no_flag = compute_line_compose_range(2, 8, 20, 0);
        assert_eq!(
            no_flag,
            LineComposeRange {
                start: 2,
                end: 8,
                skip_start: 0,
                skip_end: 0
            }
        );
    }

    #[test]
    fn sanitize_line_attrs_zeroes_or_flags_negative() {
        let mut attrs = [1, -5, 3, -1];
        assert!(!sanitize_line_attrs(&mut attrs, false));
        assert_eq!(attrs, [1, 0, 3, 0]);

        let mut attrs2 = [1, -2, 3];
        assert!(sanitize_line_attrs(&mut attrs2, true));
        assert_eq!(attrs2, [1, -2, 3]);
    }

    #[test]
    fn is_covered_above_respects_message_grid_row() {
        assert!(!is_covered_above(2, 0, true, 5, 10, false));
        assert!(is_covered_above(2, 0, true, 10, 10, false));
        assert!(is_covered_above(2, 0, true, 9, 10, true));
        assert!(is_covered_above(3, 0, true, 2, 10, false));
    }

    #[test]
    fn clamp_raw_line_and_scroll_rows() {
        assert_eq!(clamp_raw_line_cols(5, 30, 20), Some((20, 20)));
        assert_eq!(clamp_raw_line_cols(5, 12, 20), Some((12, 20)));
        assert_eq!(clamp_raw_line_cols(20, 25, 20), None);
        assert_eq!(scroll_recompose_rows(2, 10, 3), 2..7);
        assert_eq!(scroll_recompose_rows(2, 10, -3), 5..10);
        assert_eq!(debug_delay_ms(0, -10), 10);
        assert_eq!(debug_delay_ms(99, 10), 50);
        assert_eq!(clear_wrap_flag(3, false, 1, 10, 80), 2);
        assert_eq!(clear_wrap_flag(3, true, 1, 10, 80), 3);
        assert!(layer_covers_row(2, 5, 3, false, 4));
        assert!(!layer_covers_row(2, 5, 3, false, 5));
        assert!(!layer_covers_row(2, 5, 3, true, 3));
    }
}
