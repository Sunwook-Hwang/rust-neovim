//! Layer composition borrows native grids and keeps their event order.
use crate::decoration::ApiString;
use crate::ui::RemoteUi;
use crate::value::window::WindowHost;
use core::{ffi::c_void, ptr};
pub(crate) mod retired;
#[repr(C)]
pub struct Grid {
    pub handle: i32,
    pub chars: *mut u32,
    pub attrs: *mut i32,
    pub vcols: *mut i32,
    pub line_offset: *mut usize,
    pub dirty_col: *mut i32,
    pub rows: i32,
    pub cols: i32,
    pub valid: bool,
    pub throttled: bool,
    pub blending: bool,
    pub mouse_enabled: bool,
    pub zindex: i32,
    pub comp_row: i32,
    pub comp_col: i32,
    pub comp_width: i32,
    pub comp_height: i32,
    pub comp_index: usize,
    pub comp_disabled: bool,
    pub pending_comp_index_update: bool,
}
#[repr(C)]
pub struct Layers {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut *mut Grid,
}
#[repr(C)]
pub struct CompositorHost {
    pub windows: *const WindowHost,
    pub layers: *mut Layers,
    pub current: *mut *mut Grid,
    pub default_grid: *mut Grid,
    pub message_grid: *mut Grid,
    pub composed_uis: *mut i32,
    pub screen_valid: *mut bool,
    pub message_row: *mut i32,
    pub message_scrolled: *mut bool,
    pub separator_row: *mut i32,
    pub separator_char: *mut u32,
    pub buffer_size: *mut usize,
    pub chars: *mut *mut u32,
    pub attrs: *mut *mut i32,
    pub rows: *const i32,
    pub columns: *const i32,
    pub debug_flags: *const u32,
    pub debug_compositor: u32,
    pub debug_invalid: u32,
    pub write_delay: *const i64,
    pub debug_normal: *const i32,
    pub debug_clear: *const i32,
    pub debug_composed: *const i32,
    pub debug_recompose: *const i32,
    pub space: u32,
    pub braille_space: u32,
    pub reserve_layers: unsafe extern "C" fn(usize),
    pub cursor_event: unsafe extern "C" fn(i64, i64, i64),
    pub raw_event: unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i32, *const u32, *const i32),
    pub scroll_event: unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64),
    pub resize_event: unsafe extern "C" fn(i64, i64, i64),
    pub flush: unsafe extern "C" fn(),
    pub sleep: unsafe extern "C" fn(u64),
    pub separator_highlight: unsafe extern "C" fn() -> i32,
    pub invalid_position: unsafe extern "C" fn(bool, i64, i64),
    pub check_size: unsafe extern "C" fn(i64, i64),
    pub resized: unsafe extern "C" fn(i32, i32),
    pub ui: *const crate::ui::UiHost,
    pub groups: *const crate::highlight_group::boundary::BoundaryHost,
    pub grids: *const crate::grid::controller::Host,
}
unsafe fn layer(h: &CompositorHost, i: usize) -> *mut Grid {
    unsafe { *(*h.layers).items.add(i) }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { p.cast::<u8>().add(offset).cast::<T>().read() }
}
unsafe fn should_draw(h: &CompositorHost) -> bool {
    unsafe { *h.composed_uis != 0 && *h.screen_valid }
}
unsafe fn set_grid(h: &CompositorHost, handle: i32) -> bool {
    unsafe {
        if (**h.current).handle == handle {
            return true;
        }
        for i in 0..(*h.layers).size {
            let grid = layer(h, i);
            if (*grid).handle == handle {
                *h.current = grid;
                return true;
            }
        }
        false
    }
}
unsafe fn debug_delay(h: &CompositorHost, lines: i64) {
    unsafe {
        (h.flush)();
        (h.sleep)((lines.clamp(1, 5) as u64).wrapping_mul((*h.write_delay).unsigned_abs()));
    }
}
unsafe fn compose_debug(
    h: &CompositorHost,
    start_row: i64,
    end_row: i64,
    start: i64,
    end: i64,
    syntax: i32,
    delay: bool,
) {
    unsafe {
        if (*h.debug_flags & h.debug_compositor) == 0 || start >= end {
            return;
        }
        let end_row = end_row.min((*h.default_grid).rows as i64);
        let end = end.min((*h.default_grid).cols as i64);
        let attr = crate::highlight_group::boundary::reovim_group_syn_id2attr(syntax, h.groups);
        if delay {
            debug_delay(h, end_row - start_row);
        }
        let mut row = start_row as i32;
        while (row as i64) < end_row {
            (h.raw_event)(
                1,
                row as i64,
                start,
                start,
                end,
                attr as i64,
                0,
                *h.chars,
                *h.attrs,
            );
            row += 1;
        }
        if delay {
            debug_delay(h, end_row - start_row);
        }
    }
}
unsafe fn compose_line(h: &CompositorHost, row: i64, start: i64, end: i64, mut flags: i32) {
    unsafe {
        let mut start = start.max(0);
        let mut end = end;
        let mut skip_start = 0;
        let mut skip_end = 0;
        if start > 0 && (flags & 2) != 0 {
            start -= 1;
            skip_start = 1;
        }
        if end < (*h.default_grid).cols as i64 && (flags & 2) != 0 {
            end += 1;
            skip_end = 1;
        }
        let mut col = start as i32;
        let mut grid: *mut Grid = ptr::null_mut();
        let off = (*(*h.default_grid).line_offset.add(row as usize)).wrapping_add(start as usize);
        let bg_chars = (*h.default_grid).chars.add(off);
        let bg_attrs = (*h.default_grid).attrs.add(off);
        while (col as i64) < end {
            let mut until = 0;
            for i in 0..(*h.layers).size {
                let g = layer(h, i);
                let width = (*g).cols.min((*g).comp_width);
                let height = (*g).rows.min((*g).comp_height);
                if (*g).comp_row as i64 > row
                    || row >= ((*g).comp_row + height) as i64
                    || (*g).comp_disabled
                {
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
            debug_assert!(!grid.is_null() && until > col && until <= (*h.default_grid).cols);
            let n = (until - col) as usize;
            let output = (col as i64 - start) as usize;
            if row == *h.separator_row as i64 && (*grid).comp_index <= (*h.message_grid).comp_index
            {
                grid = h.message_grid;
                let attr = (h.separator_highlight)();
                for i in output..output + n {
                    (*h.chars).add(i).write(*h.separator_char);
                    (*h.attrs).add(i).write(attr);
                }
            } else {
                let offset = (*(*grid)
                    .line_offset
                    .add((row - (*grid).comp_row as i64) as usize))
                .wrapping_add((col - (*grid).comp_col) as usize);
                ptr::copy_nonoverlapping((*grid).chars.add(offset), (*h.chars).add(output), n);
                ptr::copy_nonoverlapping((*grid).attrs.add(offset), (*h.attrs).add(output), n);
                if (*grid).comp_col + (*grid).cols > until && *(*grid).chars.add(offset + n) == 0 {
                    *(*h.chars).add((until as i64 - 1 - start) as usize) = h.space;
                    if col as i64 == start && n == 1 {
                        skip_start = 0;
                    }
                }
            }
            if (*grid).blending {
                let mut i = output;
                while i < (until as i64 - start) as usize {
                    let mut width = 1;
                    let cell = *(*h.chars).add(i);
                    let mut thru =
                        (cell == h.space || cell == h.braille_space) && *bg_chars.add(i) != 0;
                    if i + 1 < (end - start) as usize && *bg_chars.add(i + 1) == 0 {
                        width = 2;
                        let next = *(*h.chars).add(i + 1);
                        thru &= next == h.space || next == h.braille_space;
                    }
                    *(*h.attrs).add(i) = crate::highlight::core::hl_blend_attrs(
                        *bg_attrs.add(i),
                        *(*h.attrs).add(i),
                        &mut thru,
                        &*(*(*h.groups).groups).core,
                    );
                    if width == 2 {
                        *(*h.attrs).add(i + 1) = crate::highlight::core::hl_blend_attrs(
                            *bg_attrs.add(i + 1),
                            *(*h.attrs).add(i + 1),
                            &mut thru,
                            &*(*(*h.groups).groups).core,
                        );
                    }
                    if thru {
                        ptr::copy_nonoverlapping(bg_chars.add(i), (*h.chars).add(i), width);
                    }
                    i += width;
                }
            }
            if *(*h.chars).add(output) == 0 {
                *(*h.chars).add(output) = h.space;
                if col as i64 == end - 1 {
                    skip_end = 0;
                }
            } else if col as i64 == start && n > 1 && *(*h.chars).add(1) == 0 {
                skip_start = 0;
            }
            col = until;
        }
        if *(*h.chars).add((end - start - 1) as usize) == 0 {
            skip_end = 0;
        }
        (h.check_size)(row, end);
        if grid.is_null()
            || !(grid == h.default_grid || ((*grid).comp_col == 0 && (*grid).cols == *h.columns))
        {
            flags &= !1;
        }
        for i in skip_start..end - skip_end - start {
            let attr = (*h.attrs).add(i as usize);
            if *attr < 0 {
                if (*h.debug_flags & h.debug_invalid) != 0 {
                    std::process::abort();
                }
                *attr = 0;
            }
        }
        (h.raw_event)(
            1,
            row,
            start + skip_start,
            end - skip_end,
            end - skip_end,
            0,
            flags,
            (*h.chars).add(skip_start as usize),
            (*h.attrs).add(skip_start as usize),
        );
    }
}
unsafe fn compose_area(h: &CompositorHost, start_row: i64, end_row: i64, start: i64, end: i64) {
    unsafe {
        compose_debug(h, start_row, end_row, start, end, *h.debug_recompose, true);
        let end_row = end_row.min((*h.default_grid).rows as i64);
        let end = end.min((*h.default_grid).cols as i64);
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
unsafe fn compose_grid(h: &CompositorHost, grid: *mut Grid) {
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
unsafe fn covered_above(h: &CompositorHost, row: i32) -> bool {
    unsafe {
        let above_message = layer(h, (*h.layers).size - 1) == h.message_grid
            && row < *h.message_row - i32::from(*h.message_scrolled);
        (*h.layers).size - usize::from(above_message) > (**h.current).comp_index + 1
    }
}
unsafe fn raise_grid(h: &CompositorHost, grid: *mut Grid, index: usize) {
    unsafe {
        let old = (*grid).comp_index;
        for i in old..index {
            let moved = layer(h, i + 1);
            *(*h.layers).items.add(i) = moved;
            (*moved).comp_index = i;
            (*moved).pending_comp_index_update = true;
        }
        *(*h.layers).items.add(index) = grid;
        (*grid).comp_index = index;
        (*grid).pending_comp_index_update = true;
        for i in old..index {
            let other = layer(h, i);
            compose_area(
                h,
                (*grid).comp_row.max((*other).comp_row) as i64,
                ((*grid).comp_row + (*grid).rows).min((*other).comp_row + (*other).rows) as i64,
                (*grid).comp_col.max((*other).comp_col) as i64,
                ((*grid).comp_col + (*grid).cols).min((*other).comp_col + (*other).cols) as i64,
            );
        }
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Host references live native compositor state; arguments obey the native UI contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* host: *const CompositorHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
macro_rules! internal {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Host references live native compositor state; arguments obey the native UI contract.
        pub unsafe extern "C" fn $name($($arg: $ty,)* host: *const CompositorHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
internal!(reovim_ui_comp_detach, (ui: *mut RemoteUi) -> (), h, {
    *h.composed_uis -= 1;
    if *h.composed_uis == 0 {
        crate::allocation::reovim_xfree((*h.chars).cast(), (*(*h.ui).messages).allocation); *h.chars = ptr::null_mut();
        crate::allocation::reovim_xfree((*h.attrs).cast(), (*(*h.ui).messages).allocation); *h.attrs = ptr::null_mut();
        *h.buffer_size = 0;
    }
    (*ui).composed = false;
});
internal!(reovim_ui_comp_layers_adjust, (index: usize, raise: bool) -> (), h, {
    let mut index = index;
    let size = (*h.layers).size;
    let grid = layer(h, index);
    if raise {
        while index < size - 1 && (*grid).zindex > (*layer(h, index + 1)).zindex {
            let moved = layer(h, index + 1); *(*h.layers).items.add(index) = moved;
            (*moved).comp_index = index; (*moved).pending_comp_index_update = true; index += 1;
        }
    } else {
        while index > 0 && (*grid).zindex < (*layer(h, index - 1)).zindex {
            let moved = layer(h, index - 1); *(*h.layers).items.add(index) = moved;
            (*moved).comp_index = index; (*moved).pending_comp_index_update = true; index -= 1;
        }
    }
    *(*h.layers).items.add(index) = grid; (*grid).comp_index = index; (*grid).pending_comp_index_update = true;
});
internal!(reovim_ui_comp_put_grid, (grid: *mut Grid, row: i32, col: i32, height: i32, width: i32, valid: bool, on_top: bool) -> bool, h, {
    (*grid).pending_comp_index_update = true;
    let moved;
    if (*grid).comp_index != 0 {
        moved = row != (*grid).comp_row || col != (*grid).comp_col;
        if should_draw(h) {
            (*grid).comp_disabled = true;
            compose_area(h, (*grid).comp_row as i64, row as i64, (*grid).comp_col as i64, ((*grid).comp_col + (*grid).comp_width) as i64);
            if (*grid).comp_col < col { compose_area(h, row.max((*grid).comp_row) as i64, (row + height).min((*grid).comp_row + (*grid).comp_height) as i64, (*grid).comp_col as i64, col as i64); }
            if col + width < (*grid).comp_col + (*grid).comp_width { compose_area(h, row.max((*grid).comp_row) as i64, (row + height).min((*grid).comp_row + (*grid).comp_height) as i64, (col + width) as i64, ((*grid).comp_col + (*grid).comp_width) as i64); }
            compose_area(h, (row + height) as i64, ((*grid).comp_row + (*grid).comp_height) as i64, (*grid).comp_col as i64, ((*grid).comp_col + (*grid).comp_width) as i64);
            (*grid).comp_disabled = false;
        }
        (*grid).comp_row = row; (*grid).comp_col = col;
    } else {
        moved = true;
        debug_assert!((0..(*h.layers).size).all(|i| layer(h, i) != grid));
        let mut index = (*h.layers).size;
        while index > 0 && (*layer(h, index - 1)).zindex > (*grid).zindex { index -= 1; }
        let w = &*h.windows;
        let win = *w.current_win;
        if !win.is_null() && layer(h, index - 1) == win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>() && (*layer(h, index - 1)).zindex == (*grid).zindex && !on_top { index -= 1; }
        (h.reserve_layers)((*h.layers).size + 1);
        (*h.layers).size += 1;
        for i in (index + 1..(*h.layers).size).rev() {
            let moved = layer(h, i - 1); *(*h.layers).items.add(i) = moved;
            (*moved).comp_index = i; (*moved).pending_comp_index_update = true;
        }
        *(*h.layers).items.add(index) = grid;
        (*grid).comp_row = row; (*grid).comp_col = col; (*grid).comp_index = index; (*grid).pending_comp_index_update = true;
    }
    (*grid).comp_height = height; (*grid).comp_width = width;
    if moved && valid && should_draw(h) { compose_area(h, (*grid).comp_row as i64, ((*grid).comp_row + (*grid).rows) as i64, (*grid).comp_col as i64, ((*grid).comp_col + (*grid).cols) as i64); }
    moved
});
internal!(reovim_ui_comp_remove_grid, (grid: *mut Grid) -> (), h, {
    debug_assert!(grid != h.default_grid);
    if (*grid).comp_index == 0 { return; }
    if *h.current == grid { *h.current = h.default_grid; }
    for i in (*grid).comp_index..(*h.layers).size - 1 {
        let moved = layer(h, i + 1); *(*h.layers).items.add(i) = moved;
        (*moved).comp_index = i; (*moved).pending_comp_index_update = true;
    }
    (*h.layers).size -= 1; (*grid).comp_index = 0; (*grid).pending_comp_index_update = true;
    compose_grid(h, grid);
});
internal!(reovim_ui_comp_set_grid, (handle: i32) -> bool, h, { set_grid(h, handle) });
internal!(reovim_ui_comp_raise_grid, (grid: *mut Grid, index: usize) -> (), h, { raise_grid(h, grid, index); });
internal!(reovim_ui_comp_grid_cursor_goto, (handle: i64, row: i64, col: i64) -> (), h, {
    if !set_grid(h, handle as i32) { return; }
    let grid = *h.current;
    let row = (*grid).comp_row + row as i32;
    let col = (*grid).comp_col + col as i32;
    if grid != h.default_grid {
        let mut index = (*h.layers).size - 1;
        while index > 1 && (*layer(h, index)).zindex > (*grid).zindex { index -= 1; }
        if (*grid).comp_index < index { raise_grid(h, grid, index); }
    }
    if col >= (*h.default_grid).cols || row >= (*h.default_grid).rows { return; }
    (h.cursor_event)(1, row as i64, col as i64);
});
unsafe fn contains(grid: *mut Grid, row: i32, col: i32, top: i32, left: i32) -> bool {
    unsafe { row >= top && row < top + (*grid).rows && col >= left && col < left + (*grid).cols }
}
internal!(reovim_ui_comp_mouse_focus, (row: i32, col: i32) -> *mut Grid, h, {
    for i in (1..(*h.layers).size).rev() {
        let grid = layer(h, i);
        if (*grid).mouse_enabled && contains(grid, row, col, (*grid).comp_row, (*grid).comp_col) { return grid; }
    }
    if crate::ui::reovim_ui_has(6, h.ui) {
        let w = &*h.windows;
        let mut win = *w.first_win;
        while !win.is_null() {
            let grid = win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>();
            if (*grid).mouse_enabled && contains(grid, row, col, load(win, crate::value::window::WIN_ROW), load(win, crate::value::window::WIN_COL)) { return grid; }
            win = load(win, crate::value::window::WIN_NEXT);
        }
    }
    ptr::null_mut()
});
internal!(reovim_ui_comp_get_grid_at_coord, (row: i32, col: i32) -> *mut Grid, h, {
    for i in (1..(*h.layers).size).rev() {
        let grid = layer(h, i);
        if contains(grid, row, col, (*grid).comp_row, (*grid).comp_col) { return grid; }
    }
    let w = &*h.windows;
    let mut win = *w.first_win;
    while !win.is_null() {
        let grid = win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>();
        if contains(grid, row, col, (*grid).comp_row, (*grid).comp_col) && !load::<bool>(win, crate::value::window::WIN_HIDE) { return grid; }
        win = load(win, crate::value::window::WIN_NEXT);
    }
    h.default_grid
});
export!(reovim_compose_line, (row: i64, start: i64, end: i64, flags: i32) -> (), h, { compose_line(h, row, start, end, flags); });
export!(reovim_compose_debug, (start_row: i64, end_row: i64, start: i64, end: i64, syntax: i32, delay: bool) -> (), h, { compose_debug(h, start_row, end_row, start, end, syntax, delay); });
internal!(reovim_compose_area, (start_row: i64, end_row: i64, start: i64, end: i64) -> (), h, { compose_area(h, start_row, end_row, start, end); });
internal!(reovim_ui_comp_raw_line, (handle: i64, row: i64, start: i64, end: i64, clear: i64, attr: i64, flags: i32, chars: *const u32, attrs: *const i32) -> (), h, {
    if !should_draw(h) || !set_grid(h, handle as i32) { return; }
    let (mut row, mut start, mut end, mut clear, mut flags) = (row, start, end, clear, flags);
    row += (**h.current).comp_row as i64; start += (**h.current).comp_col as i64;
    end += (**h.current).comp_col as i64; clear += (**h.current).comp_col as i64;
    if *h.current != h.default_grid { flags &= !1; }
    debug_assert!(end <= clear);
    if row >= (*h.default_grid).rows as i64 { (h.invalid_position)(true, row, handle); return; }
    if clear > (*h.default_grid).cols as i64 {
        (h.invalid_position)(false, clear, handle);
        if start >= (*h.default_grid).cols as i64 { return; }
        clear = (*h.default_grid).cols as i64; end = end.min(clear);
    }
    if (flags & 2) != 0 || covered_above(h, row as i32) || (**h.current).blending {
        compose_debug(h, row, row + 1, start, clear, *h.debug_composed, true);
        compose_line(h, row, start, clear, flags);
    } else {
        compose_debug(h, row, row + 1, start, end, *h.debug_normal, end >= clear);
        compose_debug(h, row, row + 1, end, clear, *h.debug_clear, true);
        debug_assert!((0..(end - start) as usize).all(|i| *attrs.add(i) >= 0));
        (h.raw_event)(1, row, start, end, clear, attr, flags, chars, attrs);
    }
});
internal!(reovim_ui_comp_set_screen_valid, (valid: bool) -> bool, h, {
    let previous = *h.screen_valid; *h.screen_valid = valid;
    if !valid { *h.separator_row = -1; }
    previous
});
internal!(reovim_ui_comp_msg_set_pos, (_grid: i64, row: i64, scrolled: bool, separator: ApiString, _zindex: i64, _compindex: i64) -> (), h, {
    (*h.message_grid).pending_comp_index_update = true; (*h.message_grid).comp_row = row as i32;
    if scrolled && row > 0 {
        *h.separator_row = row as i32 - 1;
        if !separator.data.is_null() { *h.separator_char = crate::grid::controller::schar_from_buf(separator.data, separator.size, &*h.grids); }
    } else { *h.separator_row = -1; }
    if row > *h.message_row as i64 && should_draw(h) {
        compose_area(h, (*h.message_row - 1).max(0) as i64, row, 0, (*h.default_grid).cols as i64);
    } else if row < *h.message_row as i64 && should_draw(h) && (*h.message_row < *h.rows || (scrolled && !*h.message_scrolled)) {
        let delta = *h.message_row - row as i32;
        if (*h.message_grid).blending { compose_area(h, (row as i32 - i32::from(scrolled)).max(0) as i64, (*h.rows - delta) as i64, 0, *h.columns as i64); }
        else {
            let first = (row as i32 - i32::from(*h.message_scrolled)).max(0);
            (h.scroll_event)(1, first as i64, *h.rows as i64, 0, *h.columns as i64, delta as i64, 0);
            if scrolled && !*h.message_scrolled && row > 0 { compose_area(h, row - 1, row, 0, *h.columns as i64); }
        }
    }
    *h.message_row = row as i32; *h.message_scrolled = scrolled;
});
internal!(reovim_ui_comp_grid_scroll, (handle: i64, top: i64, bottom: i64, left: i64, right: i64, rows: i64, cols: i64) -> (), h, {
    if !should_draw(h) || !set_grid(h, handle as i32) { return; }
    let (mut top, mut bottom, mut left, mut right) = (top, bottom, left, right);
    top += (**h.current).comp_row as i64; bottom += (**h.current).comp_row as i64;
    left += (**h.current).comp_col as i64; right += (**h.current).comp_col as i64;
    if covered_above(h, (bottom - rows.max(0)) as i32) || (**h.current).blending {
        compose_debug(h, top, bottom, left, right, *h.debug_recompose, true);
        let mut row = (top + (-rows).max(0)) as i32;
        while (row as i64) < bottom - rows.max(0) {
            let grid = *h.current;
            let offset = (*(*grid).line_offset.add((row - (*grid).comp_row) as usize)).wrapping_add(left as usize).wrapping_sub((*grid).comp_col as usize);
            if *(*grid).attrs.add(offset) >= 0 { compose_line(h, row as i64, left, right, 0); }
            row += 1;
        }
    } else {
        (h.scroll_event)(1, top, bottom, left, right, rows, cols);
        if (*h.debug_flags & h.debug_compositor) != 0 { debug_delay(h, 2); }
    }
});
internal!(reovim_ui_comp_grid_resize, (handle: i64, width: i64, height: i64) -> (), h, {
    if handle == 1 {
        (h.resize_event)(1, width, height); (h.resized)(width as i32, height as i32);
        let size = width as usize;
        if *h.buffer_size != size {
            crate::allocation::reovim_xfree((*h.chars).cast(), (*(*h.ui).messages).allocation); crate::allocation::reovim_xfree((*h.attrs).cast(), (*(*h.ui).messages).allocation);
            *h.chars = crate::allocation::reovim_xmalloc(size.wrapping_mul(core::mem::size_of::<u32>()), (*(*h.ui).messages).allocation).cast();
            *h.attrs = crate::allocation::reovim_xmalloc(size.wrapping_mul(core::mem::size_of::<i32>()), (*(*h.ui).messages).allocation).cast();
            *h.buffer_size = size;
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_compositorhost(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
        core::mem::size_of::<CompositorHost>(),
        core::mem::align_of::<CompositorHost>(),
        core::mem::offset_of!(CompositorHost, windows),
        core::mem::offset_of!(CompositorHost, layers),
        core::mem::offset_of!(CompositorHost, current),
        core::mem::offset_of!(CompositorHost, default_grid),
        core::mem::offset_of!(CompositorHost, message_grid),
        core::mem::offset_of!(CompositorHost, composed_uis),
        core::mem::offset_of!(CompositorHost, screen_valid),
        core::mem::offset_of!(CompositorHost, message_row),
        core::mem::offset_of!(CompositorHost, message_scrolled),
        core::mem::offset_of!(CompositorHost, separator_row),
        core::mem::offset_of!(CompositorHost, separator_char),
        core::mem::offset_of!(CompositorHost, buffer_size),
        core::mem::offset_of!(CompositorHost, chars),
        core::mem::offset_of!(CompositorHost, attrs),
        core::mem::offset_of!(CompositorHost, rows),
        core::mem::offset_of!(CompositorHost, columns),
        core::mem::offset_of!(CompositorHost, debug_flags),
        core::mem::offset_of!(CompositorHost, debug_compositor),
        core::mem::offset_of!(CompositorHost, debug_invalid),
        core::mem::offset_of!(CompositorHost, write_delay),
        core::mem::offset_of!(CompositorHost, debug_normal),
        core::mem::offset_of!(CompositorHost, debug_clear),
        core::mem::offset_of!(CompositorHost, debug_composed),
        core::mem::offset_of!(CompositorHost, debug_recompose),
        core::mem::offset_of!(CompositorHost, space),
        core::mem::offset_of!(CompositorHost, braille_space),
        core::mem::offset_of!(CompositorHost, reserve_layers),
        core::mem::offset_of!(CompositorHost, cursor_event),
        core::mem::offset_of!(CompositorHost, raw_event),
        core::mem::offset_of!(CompositorHost, scroll_event),
        core::mem::offset_of!(CompositorHost, resize_event),
        core::mem::offset_of!(CompositorHost, flush),
        core::mem::offset_of!(CompositorHost, sleep),
        core::mem::offset_of!(CompositorHost, separator_highlight),
        core::mem::offset_of!(CompositorHost, invalid_position),
        core::mem::offset_of!(CompositorHost, check_size),
        core::mem::offset_of!(CompositorHost, resized),
        core::mem::offset_of!(CompositorHost, ui),
        core::mem::offset_of!(CompositorHost, groups),
        core::mem::offset_of!(CompositorHost, grids),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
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
 let size=(*h.layers).size;(h.reserve_layers)(size+1);*(*h.layers).items.add(size)=h.default_grid;(*h.layers).size=size+1;*h.current=h.default_grid;
});
export!(reovim_ui_comp_free_all_mem, () -> (), h, { crate::allocation::reovim_xfree((*h.layers).items.cast(), (*(*h.ui).messages).allocation);crate::allocation::reovim_xfree((*h.chars).cast(), (*(*h.ui).messages).allocation);crate::allocation::reovim_xfree((*h.attrs).cast(), (*(*h.ui).messages).allocation); });
export!(reovim_ui_comp_attach, (ui:*mut RemoteUi) -> (), h, { *h.composed_uis+=1;(*ui).composed=true; });
export!(reovim_ui_comp_should_draw, () -> bool, h, { should_draw(h) });
/// # Safety
/// Hosts reference live compositor and group storage.
pub unsafe extern "C" fn reovim_ui_comp_syn_init(
    groups: *const crate::highlight_group::GroupHost,
    host: *const CompositorHost,
) {
    unsafe {
        let h = &*host;
        for (name, dest) in [
            (c"RedrawDebugNormal", h.debug_normal),
            (c"RedrawDebugClear", h.debug_clear),
            (c"RedrawDebugComposed", h.debug_composed),
            (c"RedrawDebugRecompose", h.debug_recompose),
        ] {
            *dest.cast_mut() = crate::highlight_group::reovim_syn_check_group(
                name.as_ptr().cast(),
                name.to_bytes().len(),
                groups,
            );
        }
    }
}

pub(crate) unsafe fn ui_comp_syn_init() {
    unsafe {
        reovim_ui_comp_syn_init(
            crate::host_tables::highlight_group(),
            crate::host_tables::compositor(),
        )
    }
}
