//! Mouse byte/virtual-column and screen-line decisions reuse the window text owner.
pub mod click;
pub mod control;
pub mod jump;
pub mod retired;
use super::viewport::{buffer, col_off, col_off2, position};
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
macro_rules! mouse {
 ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Editor pointers and screen/line state satisfy the corresponding Native mouse contract.
 #[allow(unused_unsafe)]
 pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
 };
}
use super::plines::next;
#[inline(never)]
unsafe fn column(w: *mut c_void, n: i32, target: i32, add: *mut i32) -> i32 {
    unsafe {
        let line = crate::storage::memline::reovim_ml_get_buf(buffer(w), n);
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        let context = scratch.as_mut_ptr();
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
        if !add.is_null() {
            *add = target - col;
        }
        ci.ptr.offset_from(line) as i32
    }
}
unsafe fn compose(w: *mut c_void, rowp: *mut i32, colp: *mut i32, linep: *mut i32) -> bool {
    unsafe {
        let mut col = *colp;
        let mut row = *rowp;
        let mut past = false;
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::RIGHTLEFT)
            != 0
        {
            col = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - 1
                - col;
        }
        let mut n = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        while row > 0 {
            let mut count = if plines::reovim_win_may_fill(w) {
                row -= if n
                    == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                {
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPFILL)
                } else {
                    plines::reovim_win_get_fill(w, n)
                };
                plines::reovim_plines_win_nofill(w, n, false)
            } else {
                plines::reovim_plines_win(w, n, false)
            };
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SKIPCOL)
                > 0
                && n == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE)
            {
                let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - col_off(w);
                if width > 0 {
                    let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL);
                    count -= if skip > width {
                        (skip - width) / (width + col_off2(w)) + 1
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
            if n == reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                .read(reovim_state::typed_refs::buf::LINES)
            {
                past = true;
                break;
            }
            row -= count;
            n += 1;
        }
        while n < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
            .read(reovim_state::typed_refs::buf::LINES)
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
            let off = col_off(w) - col_off2(w);
            col = col.max(off);
            col += row
                * (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - off);
            if n == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::TOPLINE)
            {
                col += reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL);
            }
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            == 0
        {
            col += reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL);
        }
        col -= col_off(w);
        col = col.max(0);
        *colp = col;
        *rowp = row;
        *linep = n;
        past
    }
}
unsafe fn line_len(n: i32) -> i32 {
    unsafe {
        let mut col = 0;
        let mut line = crate::storage::memline::reovim_ml_get(n);
        if *line != 0 {
            loop {
                let width = plines::reovim_win_chartabsize(
                    *crate::value::window::host::current_win(),
                    line,
                    col,
                );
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
unsafe fn longest() -> i32 {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let mut best = 0;
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::TOPLINE)
            <= (*position(current())).line
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::BOTLINE)
                > (*position(current())).line
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::BOTLINE)
                <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .read(reovim_state::typed_refs::buf::LINES)
                    + 1
        {
            let mut maximum = 0;
            let mut n = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::TOPLINE);
            while n < reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::BOTLINE)
            {
                let length = line_len(n);
                if length > maximum {
                    maximum = length;
                    best = n;
                } else if length == maximum
                    && (n - (*position(current())).line).abs()
                        < (best - (*position(current())).line).abs()
                {
                    best = n;
                }
                n += 1;
            }
        } else {
            best = (*position(current())).line;
        }
        best
    }
}
unsafe fn class(p: *mut u8) -> i32 {
    unsafe {
        let table = field::<u64>(*crate::value::window::host::current_buf(), BUFFER_CHARTAB);
        let property = crate::value::mbyte::retired::reovim_unicode_property;
        if crate::utf8::lead_length(*p) > 1 {
            return crate::unicode::reovim_mb_class(p, table, property);
        }
        let c = *p;
        if c == b' ' || c == b'\t' {
            return 0;
        }
        if crate::unicode::reovim_isword(i32::from(c), table, property) {
            return 2;
        }
        if c != 0 && b"-+*/%<>&|^!=".contains(&c) {
            1
        } else {
            i32::from(c)
        }
    }
}
unsafe fn word_start(p: *mut Position) {
    unsafe {
        let line = crate::storage::memline::reovim_ml_get((*p).line);
        let category = class(line.add((*p).col as usize));
        while (*p).col > 0 {
            let mut col = (*p).col - 1;
            col -= crate::value::mbyte::reovim_utf_head_off(line, line.add(col as usize));
            if class(line.add(col as usize)) != category {
                break;
            }
            (*p).col = col;
        }
    }
}
unsafe fn word_end(p: *mut Position) {
    unsafe {
        let line = crate::storage::memline::reovim_ml_get((*p).line);
        if **crate::startup::globals_retired::p_sel
            .get()
            .cast_const()
            .cast::<*mut u8>()
            == b'e'
            && (*p).col > 0
        {
            (*p).col -= 1;
            (*p).col -= crate::value::mbyte::reovim_utf_head_off(line, line.add((*p).col as usize));
        }
        let category = class(line.add((*p).col as usize));
        while *line.add((*p).col as usize) != 0 {
            let col = (*p).col
                + crate::grapheme::reovim_utfc_ptr2len(
                    line.add((*p).col as usize),
                    crate::value::mbyte::retired::utf_composinglike,
                );
            if class(line.add(col as usize)) != category {
                if **crate::startup::globals_retired::p_sel
                    .get()
                    .cast_const()
                    .cast::<*mut u8>()
                    == b'e'
                {
                    (*p).col = col;
                }
                break;
            }
            (*p).col = col;
        }
    }
}
unsafe fn grid_window(gridp: *mut i32, rowp: *mut i32, colp: *mut i32) -> *mut c_void {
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
            if !w.is_null()
                && !(*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::GRID)
                    .cast::<crate::value::abi_types::ScreenGrid>())
                .chars
                .is_null()
                && !(reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::FLOATING)
                    && !load::<bool>(w, crate::value::window::CONFIG_MOUSE))
            {
                *rowp = (*rowp
                    - load::<i32>(
                        w,
                        crate::value::window::WIN_GRIDVIEW
                            + core::mem::offset_of!(crate::value::abi_types::GridView, row),
                    ))
                .min(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        - 1,
                );
                *colp = (*colp
                    - load::<i32>(
                        w,
                        crate::value::window::WIN_GRIDVIEW
                            + core::mem::offset_of!(crate::value::abi_types::GridView, col),
                    ))
                .min(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                        - 1,
                );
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
            let mut w = *crate::value::window::host::first_win();
            while !w.is_null() {
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::GRID)
                    .cast::<crate::value::abi_types::ScreenGrid>()
                    == grid
                {
                    *gridp = (*grid).handle;
                    *rowp -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::ROW)
                        + load::<i32>(
                            w,
                            crate::value::window::WIN_GRIDVIEW
                                + core::mem::offset_of!(crate::value::abi_types::GridView, row),
                        );
                    *colp -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::COL)
                        + load::<i32>(
                            w,
                            crate::value::window::WIN_GRIDVIEW
                                + core::mem::offset_of!(crate::value::abi_types::GridView, col),
                        );
                    return w;
                }
                w = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            *gridp = 1;
        }
        ptr::null_mut()
    }
}
unsafe fn inner(gridp: *mut i32, rowp: *mut i32, colp: *mut i32) -> *mut c_void {
    unsafe {
        let grid = grid_window(gridp, rowp, colp);
        if !grid.is_null() {
            return grid;
        }
        if *gridp > 1 {
            return ptr::null_mut();
        }
        let mut frame = *crate::value::window::host::topframe();
        *rowp -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::first_win(),
        )
        .read(reovim_state::typed_refs::win::ROW);
        loop {
            let layout = load::<u8>(frame, crate::value::window::FRAME_LAYOUT);
            if layout == 0 {
                break;
            }
            let row_layout = layout == 1;
            frame = load(frame, crate::value::window::FRAME_CHILD);
            while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                let width = load::<i32>(
                    frame,
                    if row_layout {
                        crate::value::window::FRAME_WIDTH
                    } else {
                        crate::value::window::FRAME_HEIGHT
                    },
                );
                let coordinate = if row_layout { &mut *colp } else { &mut *rowp };
                if *coordinate < width {
                    break;
                }
                *coordinate -= width;
                frame = load(frame, crate::value::window::FRAME_NEXT);
            }
        }
        let candidate = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
        let mut w = *crate::value::window::host::first_win();
        while !w.is_null() {
            if w == candidate {
                *rowp -= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT);
                return w;
            }
            w = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        ptr::null_mut()
    }
}
mouse!(reovim_vcol2col,(w:*mut c_void,n:i32,col:i32,add:*mut i32)->i32,{column(w,n,col,add)});
mouse!(reovim_mouse_comp_pos,(w:*mut c_void,row:*mut i32,col:*mut i32,n:*mut i32)->bool,{compose(w,row,col,n)});
mouse!(reovim_scroll_line_len,(n:i32)->i32,{line_len(n)});
mouse!(reovim_find_longest_lnum,()->i32,{longest()});
mouse!(reovim_get_mouse_class,(p:*mut u8)->i32,{class(p)});
mouse!(reovim_find_start_of_word,(p:*mut Position)->(),{word_start(p)});
mouse!(reovim_find_end_of_word,(p:*mut Position)->(),{word_end(p)});
mouse!(reovim_mouse_find_grid_win,(grid:*mut i32,row:*mut i32,col:*mut i32)->*mut c_void,{grid_window(grid,row,col)});
mouse!(reovim_mouse_find_win_inner,(grid:*mut i32,row:*mut i32,col:*mut i32)->*mut c_void,{inner(grid,row,col)});
mouse!(reovim_mouse_find_win_outer,(grid:*mut i32,row:*mut i32,col:*mut i32)->*mut c_void,{let w=inner(grid,row,col);if !w.is_null(){*row+=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::ROW_OFFSET);*col+=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::COL_OFFSET);}w});

#[inline(never)]
unsafe fn horizontal(left: i32) -> bool {
    unsafe {
        let w = *crate::value::window::host::current_win();
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::WRAP)
            != 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL)
                == left
        {
            return false;
        }
        if !crate::foundations::state_retired::entry_virtual_active(w)
            && left > line_len((*position(w)).line)
        {
            (*position(w)).line = longest();
            (*position(w)).col = 0;
        }
        let mut scratch =
            core::mem::MaybeUninit::<crate::input::edit::text::CharacterSizeContext>::uninit();
        super::reovim_set_leftcol(left, scratch.as_mut_ptr().cast())
    }
}
unsafe fn mouse_position(p: *mut Position) -> i32 {
    unsafe {
        let mut grid = reovim_base::editor_globals::mouse_grid();
        let mut row = reovim_base::editor_globals::mouse_row();
        let mut col = reovim_base::editor_globals::mouse_col();
        if row < 0 || col < 0 {
            return 0;
        }
        let w = inner(&mut grid, &mut row, &mut col);
        if w.is_null() {
            return 0;
        }
        let wr = row;
        let wc = col;
        let past = compose(w, &mut row, &mut col, &mut (*p).line);
        if !past
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::STATUSCOLUMN)
                != 0
            && (if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::RIGHTLEFT)
                != 0
            {
                wc >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - col_off(w)
            } else {
                wc < col_off(w)
            })
        {
            return 0x1000;
        }
        let height = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
        if wr
            >= height
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::STATUS_HEIGHT)
        {
            let bottom = *crate::value::window::host::rows()
                - *crate::value::window::host::command_height() as i32;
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
        if wr < 0
            && wr
                + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                >= 0
        {
            return 0x800;
        }
        if wc
            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
        {
            return 4;
        }
        if w != *crate::value::window::host::current_win() || past {
            return 0;
        }
        (*p).col = column(w, (*p).line, col, &mut (*p).extra);
        1
    }
}
unsafe fn check_grid(col: *mut i32, flags: *mut i32) {
    unsafe {
        let w = *crate::value::window::host::current_win();
        let mut g = reovim_base::editor_globals::mouse_grid();
        let mut r = reovim_base::editor_globals::mouse_row();
        let mut c = reovim_base::editor_globals::mouse_col();
        if inner(&mut g, &mut r, &mut c) != w
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::REDRAW_TYPE)
                != 0
        {
            return;
        }
        let mut sr = 0;
        let mut sc = 0;
        let grid = crate::upcalls_l6_grid::reovim_upcall_l6g_grid_adjust(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::GRIDVIEW)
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
mouse!(reovim_setmouse,()->(),{crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();crate::upcalls_l6_ui::reovim_upcall_l6u_check_mouse();});
/// # Safety
/// Pure key classification; retains the C ABI entry point.
pub unsafe extern "C" fn reovim_is_mouse_key(key: i32) -> bool {
    retired::reovim_mouse_keys.contains(&key)
}
mouse!(reovim_mouse_model_popup,()->bool,{**mouse_model()==b'p'});
mouse!(reovim_set_mouse_topline,(w:*mut c_void)->(),{
    let win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w);
    let topline = win.read(reovim_state::typed_refs::win::TOPLINE);
    let topfill = win.read(reovim_state::typed_refs::win::TOPFILL);
    with_mouse_state(|s| s.set_topline(topline, topfill));
});
/// # Safety
/// Resets the main-thread drag window handle; retains the C ABI entry point.
pub unsafe extern "C" fn reovim_reset_dragwin() {
    with_mouse_state(MouseRuntimeState::reset_dragwin);
}
mouse!(reovim_do_mousescroll_horiz,(left:i32)->bool,{horizontal(left)});
mouse!(reovim_get_fpos_of_mouse,(p:*mut Position)->i32,{mouse_position(p)});
mouse!(reovim_mouse_check_grid,(col:*mut i32,flags:*mut i32)->(),{check_grid(col,flags)});

mouse!(reovim_f_getmousepos,(_args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),{let(mut r,mut c,mut g)=(reovim_base::editor_globals::mouse_row(),reovim_base::editor_globals::mouse_col(),reovim_base::editor_globals::mouse_grid());
 let(mut id,mut wr,mut wc,mut n,mut col,mut add)=(0,0,0,0,0,0);
 crate::value::reovim_tv_dict_alloc_ret(ret);let d=(*ret).data.dict;
 for(key,value)in[(c"screenrow",i64::from(reovim_base::editor_globals::mouse_row())+1),(c"screencol",i64::from(reovim_base::editor_globals::mouse_col())+1)]{crate::value::reovim_tv_dict_add_nr(d,key.as_ptr().cast(),key.to_bytes().len(),value);}
 let w=inner(&mut g,&mut r,&mut c);
 if !w.is_null(){let height=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::HEIGHT)+reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::HSEP)+reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::STATUS_HEIGHT);
  if r<height+*field::<i32>(w,crate::value::window::WIN_BORDER_ADJ).add(2){
   id=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::HANDLE);wr=r+1+reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::ROW_OFFSET);wc=c+1+reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::COL_OFFSET);
   if r>=0&&r<reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::HEIGHT)&&c>=0&&c<reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::WIDTH){compose(w,&mut r,&mut c,&mut n);col=column(w,n,c,&mut add)+1;}
  }
 }
 for(key,value)in[(c"winid",id),(c"winrow",wr),(c"wincol",wc),(c"line",n),(c"column",col),(c"coladd",add)]{crate::value::reovim_tv_dict_add_nr(d,key.as_ptr().cast(),key.to_bytes().len(),i64::from(value));}
});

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
}
