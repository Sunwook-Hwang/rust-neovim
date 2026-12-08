//! Line/filler stepping and screen coordinates share viewport/text owners.
use super::*;
pub(crate) use crate::value::abi_types::W_BOTFILL;
#[inline]
fn side_scroll_ptr() -> *const i64 {
    crate::startup::globals_retired::p_ss
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn invalid_line_error_ptr() -> *const u8 {
    (&raw const crate::startup::globals_retired::e_invalid_line_number_nr).cast()
}
#[inline]
fn mouse_dragging_ptr() -> *const i32 {
    crate::startup::globals_retired::mouse_dragging
        .get()
        .cast_const()
        .cast()
}
/// Safe Rust snapshot of the last `(window, position)` seen by `do_check_cursorbind`,
/// replacing `reovim_cursorbind_previous_window` and `reovim_cursorbind_previous_position`.
#[derive(Clone, Copy)]
struct CursorbindState {
    window: *mut c_void,
    position: Position,
}

impl CursorbindState {
    const fn empty() -> Self {
        Self {
            window: ptr::null_mut(),
            position: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
        }
    }

    fn update_if_changed(&mut self, window: *mut c_void, pos: Position) -> bool {
        if self.window == window
            && self.position.line == pos.line
            && self.position.col == pos.col
            && self.position.extra == pos.extra
        {
            return false;
        }
        self.window = window;
        self.position = pos;
        true
    }
}

std::thread_local! {
    static CURSORBIND_STATE: core::cell::RefCell<CursorbindState> =
        const { core::cell::RefCell::new(CursorbindState::empty()) };
}
#[inline]
fn visual_select_ptr() -> *mut bool {
    crate::startup::globals_retired::VIsual_select.get().cast()
}
#[repr(C)]
pub struct LineOffset {
    pub line: i32,
    pub filler: i32,
    pub height: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScreenPos {
    row: i32,
    scol: i32,
    ccol: i32,
    ecol: i32,
}
macro_rules! scroll {
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
        /// # Safety
        /// Borrowed editor state and callback reentry obey the corresponding Native contract.
        pub unsafe fn $name($($arg:$ty),*)->$ret {
            // SAFETY: Caller passes valid live editor pointers per the scroll contract.
            unsafe{$body}
        }
    };
}
fn backwards(win: WindowRef, lp: &mut LineOffset, limit: bool) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; fold/decor/plines helpers are live on the editor thread.
    unsafe {
        if lp.filler < plines::reovim_win_get_fill(w, lp.line) {
            lp.filler += 1;
            lp.height = 1;
            return;
        }
        lp.line -= 1;
        lp.filler = 0;
        lp.height = if lp.line < 1 {
            i32::MAX
        } else if crate::value::window::eval_retired::reovim_window_folding(
            w,
            lp.line,
            &raw mut lp.line,
            ptr::null_mut(),
        ) {
            i32::from(
                !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    lp.line - 1,
                    false,
                ),
            )
        } else {
            plines::reovim_plines_win_nofill(w, lp.line, limit)
        };
    }
}
fn forwards(win: WindowRef, lp: &mut LineOffset) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; buffer/fold/decor/plines helpers are live on the editor thread.
    unsafe {
        if lp.filler < plines::reovim_win_get_fill(w, lp.line + 1) {
            lp.filler += 1;
            lp.height = 1;
            return;
        }
        lp.line += 1;
        lp.filler = 0;
        lp.height = if lp.line
            > BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
        {
            i32::MAX
        } else if crate::value::window::eval_retired::reovim_window_folding(
            w,
            lp.line,
            ptr::null_mut(),
            &raw mut lp.line,
        ) {
            i32::from(
                !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    lp.line - 1,
                    false,
                ),
            )
        } else {
            plines::reovim_plines_win_nofill(w, lp.line, true)
        };
    }
}
fn top_offset(win: WindowRef) -> bool {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; scrolloff and decor state are live.
    unsafe {
        let so = crate::options::reovim_get_scrolloff_value(w);
        let top = win.read(win::TOPLINE);
        if i64::from((*position(win)).line) < i64::from(top) + so
            || reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w)
        {
            let mut lo = LineOffset {
                line: (*position(win)).line,
                filler: 0,
                height: 0,
            };
            let mut n = win.read(win::TOPFILL);
            while i64::from(n) < so {
                backwards(win, &mut lo, true);
                if lo.line < win.read(win::TOPLINE)
                    || (lo.line == win.read(win::TOPLINE) && lo.filler > 0)
                {
                    break;
                }
                n += lo.height;
            }
            if i64::from(n) < so {
                return true;
            }
        }
        false
    }
}
fn correct_sms(win: WindowRef) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; smoothscroll and cursor state are live.
    unsafe {
        if win.read(win::SMOOTHSCROLL) == 0
            || win.read(win::WRAP) == 0
            || (*position(win)).line != win.read(win::TOPLINE)
        {
            return;
        }
        let so = crate::options::reovim_get_scrolloff_value(w);
        let width1 = win.read(win::VIEW_WIDTH) - col_off(win);
        let width2 = width1 + col_off2(win);
        let mut so_cols = if so == 0 {
            0
        } else {
            i64::from(width1) + (so - 1) * i64::from(width2)
        };
        let space = (win.read(win::VIEW_HEIGHT) - 1) * width2;
        let size = if so == 0 {
            0
        } else {
            plines::reovim_linetabsize_eol(w, win.read(win::TOPLINE))
        };
        if win.read(win::TOPLINE) == 1 && win.read(win::SKIPCOL) == 0 {
            so_cols = 0;
        } else if so_cols > i64::from(space / 2) {
            so_cols = i64::from(space / 2);
        }
        while so_cols > i64::from(size)
            && so_cols - i64::from(width2) >= i64::from(width1)
            && width1 > 0
        {
            so_cols -= i64::from(width2);
        }
        if so_cols >= i64::from(width1) && so_cols > i64::from(size) {
            so_cols -= i64::from(width1);
        }
        let skip = win.read(win::SKIPCOL);
        let overlap = if skip == 0 {
            0
        } else {
            marker(win, win.read(win::VIEW_WIDTH) - width2)
        };
        let top = i64::from(skip)
            + if so_cols != 0 {
                so_cols
            } else {
                i64::from(overlap)
            };
        let bot = i64::from(skip + width1 + (win.read(win::VIEW_HEIGHT) - 1) * width2) - so_cols;
        validate_vcol(win);
        let mut col = win.read(win::VIRTUAL_COLUMN);
        if i64::from(col) < top {
            if col < width1 {
                col += width1;
            }
            while width2 > 0 && i64::from(col) < top {
                col += width2;
            }
        } else {
            while width2 > 0 && i64::from(col) >= bot {
                col -= width2;
            }
        }
        if col != win.read(win::VIRTUAL_COLUMN) {
            *win.field(win::CURSWANT) = col;
            let rc = crate::cursor::reovim_coladvance(win, col);
            *flags(win) &= !(1 | 2 | 8 | 16 | 4);
            if rc == 0
                && win.read(win::SKIPCOL) > 0
                && (*position(win)).line
                    < BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
            {
                validate_vcol(win);
                if win.read(win::VIRTUAL_COLUMN) < win.read(win::SKIPCOL) + overlap {
                    (*position(win)).line += 1;
                    (*position(win)).col = 0;
                    (*position(win)).extra = 0;
                    *win.field(win::CURSWANT) = 0;
                    *flags(win) &= !4;
                }
            }
        }
    }
}
fn screen_position(win: WindowRef, pos: &Position, local: bool) -> ScreenPos {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; `pos` is a valid position reference.
    unsafe {
        let (mut scol, mut ccol, mut ecol, mut row, mut off) = (0, 0, 0, 0, 0);
        let mut visible = false;
        let mut folded = false;
        let mut n = pos.line;
        if n >= win.read(win::TOPLINE) && n <= win.read(win::BOTLINE) {
            folded = crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                &mut n,
                ptr::null_mut(),
            );
            row = plines::reovim_plines_m_win(w, win.read(win::TOPLINE), n - 1, i32::MAX);
            row -= adjust_plines(win);
            row += if n == win.read(win::TOPLINE) {
                win.read(win::TOPFILL)
            } else {
                plines::reovim_win_get_fill(w, n)
            };
            visible = true;
        } else if local && n >= win.read(win::TOPLINE) {
            row = win.read(win::VIEW_HEIGHT) - 1;
        }
        if (local || visible)
            && n > 0
            && n <= BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
        {
            let coloff = col_off(win);
            let rowbase = if local {
                0
            } else {
                win.read(win::ROW) + win.read(win::ROW_OFFSET)
            };
            let colbase = if local {
                0
            } else {
                win.read(win::COL) + win.read(win::COL_OFFSET)
            };
            if folded {
                row += rowbase + 1;
                off = colbase + 1 + coloff;
            } else {
                let mut pos_copy = *pos;
                plines::reovim_getvcol(w, &mut pos_copy, &mut scol, &mut ccol, &mut ecol);
                let mut col = scol + coloff;
                let width = win.read(win::VIEW_WIDTH) - coloff + col_off2(win);
                if win.read(win::WRAP) != 0 && col >= win.read(win::VIEW_WIDTH) && width > 0 {
                    let ro = if visible {
                        (col - win.read(win::VIEW_WIDTH)) / width + 1
                    } else {
                        0
                    };
                    col -= ro * width;
                    row += ro;
                }
                col -= win.read(win::LEFTCOL);
                if col >= 0
                    && col < win.read(win::VIEW_WIDTH)
                    && row >= 0
                    && row < win.read(win::VIEW_HEIGHT)
                {
                    off = col - scol + colbase + 1;
                    row += rowbase + 1;
                } else {
                    scol = 0;
                    ccol = 0;
                    ecol = 0;
                    if local {
                        off = if col < 0 {
                            -1
                        } else {
                            win.read(win::VIEW_WIDTH) + 1
                        };
                    } else {
                        row = 0;
                    }
                }
            }
        }
        ScreenPos {
            row,
            scol: scol + off,
            ccol: ccol + off,
            ecol: ecol + off,
        }
    }
}
fn virtual_column(win: WindowRef, n: i32, col: i32) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; buffer line `n` is valid.
    unsafe {
        let offset = crate::cursor::mouse::reovim_vcol2col(w, n, col - 1, ptr::null_mut());
        let line = crate::storage::memline::reovim_ml_get_buf(win.read(win::BUFFER).cast(), n);
        let mut p = line.add(offset as usize);
        if *p == 0 {
            if p == line {
                return 0;
            }
            p = p.sub(crate::value::mbyte::reovim_utf_head_off(line, p.sub(1)) as usize + 1);
        }
        p.offset_from(line) as i32 + 1
    }
}
scroll!(reovim_textpos2screenpos,(w:*mut c_void,p:*mut Position,row:*mut i32,start:*mut i32,col:*mut i32,end:*mut i32,local:bool)->(),s,{
    let sp = screen_position(WindowRef::from_raw_unchecked(w), &*p, local);
    *row = sp.row;
    *start = sp.scol;
    *col = sp.ccol;
    *end = sp.ecol;
});
scroll!(reovim_f_virtcol2col,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
    (*ret).data.number = -1;
    for i in 0..3{if crate::value::expression::reovim_tv_check_for_number_arg(args,i)==0{return;}}
    let Some(win)=WindowRef::from_raw(crate::value::window::reovim_find_win_by_nr_or_id(args)) else {return;};
    let mut error=false;let n=crate::value::reovim_tv_get_number_chk(args.add(1),&mut error)as i32;if error||n<0||n>BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES){return;}
    let col=crate::value::reovim_tv_get_number_chk(args.add(2),&mut error)as i32;if error||col<0{return;}(*ret).data.number=i64::from(virtual_column(win,n,col));
});
scroll!(reovim_f_screenpos,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
    crate::value::reovim_tv_dict_alloc_ret(ret);let dict=(*ret).data.dict;
    let Some(win)=WindowRef::from_raw(crate::value::window::reovim_find_win_by_nr_or_id(args)) else {return;};
    let mut p=Position{line:crate::value::reovim_tv_get_number_chk(args.add(1),ptr::null_mut())as i32,col:crate::value::reovim_tv_get_number_chk(args.add(2),ptr::null_mut())as i32-1,extra:0};
    if p.line>BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES){(crate::value::typval_retired::reovim_value_number_error)(invalid_line_error_ptr(),i64::from(p.line));return;}p.col=p.col.max(0);
    let sp=screen_position(win,&p,false);
    for (key,n)in[(c"row",sp.row),(c"col",sp.scol),(c"curscol",sp.ccol),(c"endcol",sp.ecol)]{crate::value::reovim_tv_dict_add_nr(dict,key.as_ptr().cast(),key.to_bytes().len(),i64::from(n));}
});
#[inline(never)]
pub(crate) fn advance(w: reovim_state::typed_refs::WindowRef, col: i32) -> i32 {
    crate::cursor::reovim_coladvance(w, col)
}
fn correct(win: WindowRef) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; scrolloff and viewport state are live.
    unsafe {
        let (mut above_wanted, mut below_wanted) = (
            crate::options::reovim_get_scrolloff_value(w),
            crate::options::reovim_get_scrolloff_value(w),
        );
        if *mouse_dragging_ptr() > 0 {
            above_wanted = i64::from(*mouse_dragging_ptr() - 1);
            below_wanted = above_wanted;
        }
        if win.read(win::TOPLINE) == 1 {
            above_wanted = 0;
            below_wanted = below_wanted.min(i64::from(win.read(win::VIEW_HEIGHT) / 2));
        }
        reovim_validate_botline_win(w);
        if win.read(win::BOTLINE)
            == BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES) + 1
            && *mouse_dragging_ptr() == 0
        {
            below_wanted = 0;
            above_wanted = above_wanted.min(i64::from((win.read(win::VIEW_HEIGHT) - 1) / 2));
        }
        let cln = (*position(win)).line;
        if i64::from(cln) >= i64::from(win.read(win::TOPLINE)) + above_wanted
            && i64::from(cln) < i64::from(win.read(win::BOTLINE)) - below_wanted
            && !reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w)
        {
            return;
        }
        if win.read(win::SMOOTHSCROLL) != 0
            && win.read(win::WRAP) == 0
            && win.read(win::CLINE_HEIGHT) == win.read(win::VIEW_HEIGHT)
        {
            reset_skip(win);
            return;
        }
        let (mut top, mut bot) = (win.read(win::TOPLINE), win.read(win::BOTLINE) - 1);
        let (mut above, mut below) = (win.read(win::TOPFILL), win.read(win::FILLER_ROWS));
        while (i64::from(above) < above_wanted || i64::from(below) < below_wanted) && top < bot {
            if i64::from(below) < below_wanted
                && (below <= above || i64::from(above) >= above_wanted)
            {
                below += plines::reovim_plines_win_full(
                    w,
                    bot,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    true,
                    true,
                );
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    bot,
                    &mut bot,
                    ptr::null_mut(),
                );
                bot -= 1;
            }
            if i64::from(above) < above_wanted
                && (above < below || i64::from(below) >= below_wanted)
            {
                above += plines::reovim_plines_win_nofill(w, top, true);
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    top,
                    ptr::null_mut(),
                    &mut top,
                );
                if top < bot {
                    above += plines::reovim_win_get_fill(w, top + 1);
                }
                top += 1;
            }
        }
        if top == bot || bot == 0 {
            (*position(win)).line = top;
        } else if top > bot {
            (*position(win)).line = bot;
        } else {
            if cln < top && win.read(win::TOPLINE) > 1 {
                (*position(win)).line = top;
                *flags(win) &= !(1 | 2 | 8 | 16);
            }
            if cln > bot
                && win.read(win::BOTLINE)
                    <= BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
            {
                (*position(win)).line = bot;
                *flags(win) &= !(1 | 2 | 8 | 16);
            }
        }
        check_moved(win);
        *flags(win) |= 128;
        *win.field(win::VIEWPORT_INVALID) = true;
    }
}
fn down(win: WindowRef, count: i32, byfold: bool) -> bool {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; buffer and fold state are live.
    unsafe {
        let mut done = 0;
        let (mut width1, mut width2) = (0, 0);
        let sms = win.read(win::WRAP) != 0 && win.read(win::SMOOTHSCROLL) != 0;
        if sms {
            width1 = win.read(win::VIEW_WIDTH) - col_off(win);
            width2 = width1 + col_off2(win);
        }
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            win.read(win::TOPLINE),
            win.field(win::TOPLINE),
            ptr::null_mut(),
        );
        reovim_validate_cursor(w);
        let mut todo = count;
        while todo > 0 {
            let top = win.read(win::TOPLINE);
            let fill = win.read(win::TOPFILL);
            let can_fill =
                fill < win.read(win::VIEW_HEIGHT) - 1 && fill < plines::reovim_win_get_fill(w, top);
            if top == 1 && !can_fill && (!sms || win.read(win::SKIPCOL) < width1) {
                break;
            }
            if sms && win.read(win::SKIPCOL) >= width1 {
                let amount = if win.read(win::SKIPCOL) >= width1 + width2 {
                    width2
                } else {
                    width1
                };
                *win.field(win::SKIPCOL) -= amount;
                redraw(w, 40);
                done += 1;
            } else if can_fill {
                *win.field(win::TOPFILL) += 1;
                done += 1;
            } else {
                *win.field(win::TOPLINE) -= 1;
                *win.field(win::SKIPCOL) = 0;
                *win.field(win::TOPFILL) = 0;
                let mut first = 0;
                if crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    win.read(win::TOPLINE),
                    &mut first,
                    ptr::null_mut(),
                ) {
                    done += i32::from(
                        !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                            w,
                            first - 1,
                            false,
                        ),
                    );
                    if !byfold {
                        todo -= win.read(win::TOPLINE) - first - 1;
                    }
                    *win.field(win::BOTLINE) -= win.read(win::TOPLINE) - first;
                    *win.field(win::TOPLINE) = first;
                } else if crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    win.read(win::TOPLINE) - 1,
                    false,
                ) {
                    todo += 1;
                } else if sms {
                    let mut size = plines::reovim_linetabsize_eol(w, win.read(win::TOPLINE));
                    if size > width1 {
                        *win.field(win::SKIPCOL) = width1;
                        size -= width1;
                        redraw(w, 40);
                    }
                    while size > width2 {
                        *win.field(win::SKIPCOL) += width2;
                        size -= width2;
                    }
                    done += 1;
                } else {
                    done += plines::reovim_plines_win_nofill(w, win.read(win::TOPLINE), true);
                }
            }
            *win.field(win::BOTLINE) -= 1;
            *flags(win) &= !(32 | 64);
            todo -= 1;
        }
        while win.read(win::TOPLINE) > 1
            && crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                w,
                win.read(win::TOPLINE) - 2,
                false,
            )
        {
            *win.field(win::TOPLINE) -= 1;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                win.read(win::TOPLINE),
                win.field(win::TOPLINE),
                ptr::null_mut(),
            );
        }
        *win.field(win::WROW) += done;
        *win.field(win::CLINE_ROW) += done;
        if (*position(win)).line == win.read(win::TOPLINE) {
            *win.field(win::CLINE_ROW) = 0;
        }
        reovim_check_topfill(w, true);
        let mut row = win.read(win::WROW);
        if win.read(win::WRAP) != 0 && win.read(win::VIEW_WIDTH) != 0 {
            validate_vcol(win);
            validate_height(win);
            row += win.read(win::CLINE_HEIGHT)
                - 1
                - win.read(win::VIRTUAL_COLUMN) / win.read(win::VIEW_WIDTH);
        }
        let mut moved = false;
        while row >= win.read(win::VIEW_HEIGHT) && (*position(win)).line > 1 {
            let mut first = 0;
            let n = (*position(win)).line;
            if crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                &mut first,
                ptr::null_mut(),
            ) {
                row -= i32::from(
                    !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        w,
                        n - 1,
                        false,
                    ),
                );
                (*position(win)).line = (first - 1).max(1);
            } else {
                row -= plines::reovim_plines_win(w, n, true);
                (*position(win)).line -= 1;
            }
            *flags(win) &= !(1 | 2 | 8 | 16 | 4);
            moved = true;
        }
        if moved {
            super::retired::foldAdjustCursor(w);
            let w_ref = win;
            advance(w_ref, w_ref.read(win::CURSWANT));
        }
        (*position(win)).line = (*position(win)).line.max(win.read(win::TOPLINE));
        moved
    }
}
fn up(win: WindowRef, count: i32, byfold: bool) -> bool {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; buffer and fold state are live.
    unsafe {
        let old_top = win.read(win::TOPLINE);
        let old_bot = win.read(win::BOTLINE);
        let sms = win.read(win::WRAP) != 0 && win.read(win::SMOOTHSCROLL) != 0;
        if sms
            || (byfold && reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w))
            || plines::reovim_win_may_fill(w)
        {
            let width1 = win.read(win::VIEW_WIDTH) - col_off(win);
            let width2 = width1 + col_off2(win);
            let mut size = 0;
            let previous = win.read(win::SKIPCOL);
            if sms {
                size = plines::reovim_linetabsize_eol(w, win.read(win::TOPLINE));
            }
            let mut todo = count;
            while todo > 0 {
                todo += i32::from(
                    crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        w,
                        win.read(win::TOPLINE) - 1,
                        false,
                    ),
                );
                if win.read(win::TOPFILL) > 0 {
                    *win.field(win::TOPFILL) -= 1;
                } else {
                    let mut n = win.read(win::TOPLINE);
                    if byfold {
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            n,
                            ptr::null_mut(),
                            &mut n,
                        );
                    }
                    if n == win.read(win::TOPLINE) && sms {
                        let add = if win.read(win::SKIPCOL) > 0 {
                            width2
                        } else {
                            width1
                        };
                        *win.field(win::SKIPCOL) += add;
                        if win.read(win::SKIPCOL) >= size {
                            if n == BufferRef::from_raw_unchecked(buffer(
                                WindowRef::from_raw_unchecked(w),
                            ))
                            .read(buf::LINES)
                            {
                                *win.field(win::SKIPCOL) -= add;
                                break;
                            }
                            n += 1;
                        }
                    } else {
                        if n >= BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast())
                            .read(buf::LINES)
                        {
                            break;
                        }
                        n += 1;
                    }
                    if n > win.read(win::TOPLINE) {
                        *win.field(win::BOTLINE) += n - win.read(win::TOPLINE);
                        *win.field(win::TOPLINE) = n;
                        *win.field(win::TOPFILL) = plines::reovim_win_get_fill(w, n);
                        *win.field(win::SKIPCOL) = 0;
                        if todo > 1 && sms {
                            size = plines::reovim_linetabsize_eol(w, win.read(win::TOPLINE));
                        }
                    }
                }
                todo -= 1;
            }
            if previous > 0 || win.read(win::SKIPCOL) > 0 {
                redraw(w, 40);
            }
        } else {
            *win.field(win::TOPLINE) += count;
            *win.field(win::BOTLINE) += count;
        }
        let length = BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES);
        *win.field(win::TOPLINE) = win.read(win::TOPLINE).min(length);
        *win.field(win::BOTLINE) = win.read(win::BOTLINE).min(length + 1);
        reovim_check_topfill(w, false);
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            win.read(win::TOPLINE),
            win.field(win::TOPLINE),
            ptr::null_mut(),
        );
        *flags(win) &= !(1 | 16 | 32);
        if (*position(win)).line < win.read(win::TOPLINE) {
            (*position(win)).line = win.read(win::TOPLINE);
            *flags(win) &= !(1 | 2 | 8 | 16 | 4);
            let w_ref = win;
            advance(w_ref, w_ref.read(win::CURSWANT));
        }
        old_top != win.read(win::TOPLINE) || old_bot != win.read(win::BOTLINE)
    }
}
scroll!(reovim_cursor_correct,(w:*mut c_void)->(),s,{correct(WindowRef::from_raw_unchecked(w))});
scroll!(reovim_scrolldown,(w:*mut c_void,count:i32,byfold:i32)->bool,s,{down(WindowRef::from_raw_unchecked(w),count,byfold!=0)});
scroll!(reovim_scrollup,(w:*mut c_void,count:i32,byfold:bool)->bool,s,{up(WindowRef::from_raw_unchecked(w),count,byfold)});
fn down_clamp() {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live `win_T`.
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let fill = WindowRef::from_raw_unchecked(current()).read(win::TOPFILL)
            < plines::reovim_win_get_fill(
                current(),
                WindowRef::from_raw_unchecked(current()).read(win::TOPLINE),
            );
        if WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) <= 1 && !fill {
            return;
        }
        reovim_validate_cursor(current());
        let mut row = WindowRef::from_raw_unchecked(current()).read(win::WROW);
        row += if fill {
            1
        } else {
            plines::reovim_plines_win_nofill(
                current(),
                WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) - 1,
                true,
            )
        };
        if WindowRef::from_raw_unchecked(current()).read(win::WRAP) != 0
            && WindowRef::from_raw_unchecked(current()).read(win::VIEW_WIDTH) != 0
        {
            validate_height(WindowRef::from_raw_unchecked(current()));
            validate_vcol(WindowRef::from_raw_unchecked(current()));
            row += WindowRef::from_raw_unchecked(current()).read(win::CLINE_HEIGHT)
                - 1
                - WindowRef::from_raw_unchecked(current()).read(win::VIRTUAL_COLUMN)
                    / WindowRef::from_raw_unchecked(current()).read(win::VIEW_WIDTH);
        }
        if i64::from(row)
            < i64::from(WindowRef::from_raw_unchecked(current()).read(win::VIEW_HEIGHT))
                - crate::options::reovim_get_scrolloff_value(current())
        {
            if fill {
                *WindowRef::from_raw_unchecked(current()).field(win::TOPFILL) += 1;
                reovim_check_topfill(current(), true);
            } else {
                *WindowRef::from_raw_unchecked(current()).field(win::TOPLINE) -= 1;
                *WindowRef::from_raw_unchecked(current()).field(win::TOPFILL) = 0;
            }
            crate::value::window::eval_retired::reovim_window_folding(
                current(),
                WindowRef::from_raw_unchecked(current()).read(win::TOPLINE),
                WindowRef::from_raw_unchecked(current()).field(win::TOPLINE),
                ptr::null_mut(),
            );
            *WindowRef::from_raw_unchecked(current()).field(win::BOTLINE) -= 1;
            *flags(WindowRef::from_raw_unchecked(current())) &= !(1 | 16 | 32);
        }
    }
}
fn up_clamp() {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
    unsafe {
        let current = || *crate::value::window::host::current_win();
        if WindowRef::from_raw_unchecked(current()).read(win::TOPLINE)
            == BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf())
                .read(buf::LINES)
            && WindowRef::from_raw_unchecked(current()).read(win::TOPFILL) == 0
        {
            return;
        }
        reovim_validate_cursor(current());
        let mut row = WindowRef::from_raw_unchecked(current()).read(win::WROW)
            - plines::reovim_plines_win_nofill(
                current(),
                WindowRef::from_raw_unchecked(current()).read(win::TOPLINE),
                true,
            )
            - WindowRef::from_raw_unchecked(current()).read(win::TOPFILL);
        if WindowRef::from_raw_unchecked(current()).read(win::WRAP) != 0
            && WindowRef::from_raw_unchecked(current()).read(win::VIEW_WIDTH) != 0
        {
            validate_vcol(WindowRef::from_raw_unchecked(current()));
            row -= WindowRef::from_raw_unchecked(current()).read(win::VIRTUAL_COLUMN)
                / WindowRef::from_raw_unchecked(current()).read(win::VIEW_WIDTH);
        }
        if i64::from(row) >= crate::options::reovim_get_scrolloff_value(current()) {
            if WindowRef::from_raw_unchecked(current()).read(win::TOPFILL) > 0 {
                *WindowRef::from_raw_unchecked(current()).field(win::TOPFILL) -= 1;
            } else {
                crate::value::window::eval_retired::reovim_window_folding(
                    current(),
                    WindowRef::from_raw_unchecked(current()).read(win::TOPLINE),
                    ptr::null_mut(),
                    WindowRef::from_raw_unchecked(current()).field(win::TOPLINE),
                );
                *WindowRef::from_raw_unchecked(current()).field(win::TOPLINE) += 1;
            }
            *WindowRef::from_raw_unchecked(current()).field(win::BOTLINE) += 1;
            *flags(WindowRef::from_raw_unchecked(current())) &= !(1 | 16 | 32);
        }
    }
}
fn cursor_bind() {
    // SAFETY: Single-threaded editor runtime; window list and `curwin` are live.
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let p = *position(WindowRef::from_raw_unchecked(current()));
        if !CURSORBIND_STATE.with_borrow_mut(|st| st.update_if_changed(current(), p)) {
            return;
        }
        let want = WindowRef::from_raw_unchecked(current()).read(win::CURSWANT);
        let set_want = WindowRef::from_raw_unchecked(current()).read(win::SET_CURSWANT);
        let old_window = current();
        let old_buffer = *crate::value::window::host::current_buf();
        let old_select = *visual_select_ptr();
        let old_active = *crate::value::window::host::visual_active();
        *visual_select_ptr() = false;
        *crate::value::window::host::visual_active() = false;
        let mut w = *crate::value::window::host::first_win();
        while !w.is_null() {
            *crate::value::window::host::current_win() = w;
            *crate::value::window::host::current_buf() =
                buffer(WindowRef::from_raw_unchecked(current()));
            if current() != old_window
                && WindowRef::from_raw_unchecked(current()).read(win::CURSORBIND) != 0
            {
                (*position(WindowRef::from_raw_unchecked(current()))).line =
                    if WindowRef::from_raw_unchecked(current()).read(win::DIFF) != 0 {
                        super::retired::diff_get_corresponding_line(old_buffer, p.line)
                    } else {
                        p.line
                    };
                (*position(WindowRef::from_raw_unchecked(current()))).col = p.col;
                (*position(WindowRef::from_raw_unchecked(current()))).extra = p.extra;
                *WindowRef::from_raw_unchecked(current()).field(win::CURSWANT) = want;
                *WindowRef::from_raw_unchecked(current()).field(win::SET_CURSWANT) = set_want;
                let restart = reovim_base::editor_globals::restart_edit();
                reovim_base::editor_globals::set_restart_edit(1);
                crate::cursor::reovim_check_cursor(current());
                if WindowRef::from_raw_unchecked(current()).read(win::SCROLLBIND) == 0 {
                    reovim_validate_cursor(current());
                }
                reovim_base::editor_globals::set_restart_edit(restart);
                crate::value::marks::reovim_mark_mb_adjustpos(
                    *crate::value::window::host::current_buf(),
                    position(WindowRef::from_raw_unchecked(current())),
                );
                redraw(current(), 10);
                if WindowRef::from_raw_unchecked(current()).read(win::SCROLLBIND) == 0 {
                    update_top(WindowRef::from_raw_unchecked(current()));
                }
                *WindowRef::from_raw_unchecked(current()).field(win::REDR_STATUS) = true;
            }
            w = WindowRef::from_raw_unchecked(w).read(win::NEXT).cast();
        }
        *visual_select_ptr() = old_select;
        *crate::value::window::host::visual_active() = old_active;
        *crate::value::window::host::current_win() = old_window;
        *crate::value::window::host::current_buf() = old_buffer;
    }
}
pub fn reovim_scrolldown_clamp() {
    down_clamp();
}
pub fn reovim_scrollup_clamp() {
    up_clamp();
}
pub fn reovim_do_check_cursorbind() {
    cursor_bind();
}
fn scroll_redraw(forward: bool, count: i32) {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live `win_T`.
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let top = WindowRef::from_raw_unchecked(current()).read(win::TOPLINE);
        let skip = WindowRef::from_raw_unchecked(current()).read(win::SKIPCOL);
        let fill = WindowRef::from_raw_unchecked(current()).read(win::TOPFILL);
        let line = (*position(WindowRef::from_raw_unchecked(current()))).line;
        let moved = if forward {
            up(WindowRef::from_raw_unchecked(current()), count, true)
        } else {
            down(WindowRef::from_raw_unchecked(current()), count, true)
        };
        if crate::options::reovim_get_scrolloff_value(current()) > 0 {
            correct(WindowRef::from_raw_unchecked(current()));
            check_moved(WindowRef::from_raw_unchecked(current()));
            *flags(WindowRef::from_raw_unchecked(current())) |= 128;
            while WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) == top
                && WindowRef::from_raw_unchecked(current()).read(win::SKIPCOL) == skip
                && WindowRef::from_raw_unchecked(current()).read(win::TOPFILL) == fill
            {
                if forward {
                    if (*position(WindowRef::from_raw_unchecked(current()))).line > line
                        || crate::input::edit::motion::reovim_cursor_down(1, false) == 0
                    {
                        break;
                    }
                } else if (*position(WindowRef::from_raw_unchecked(current()))).line < line
                    || top == 1
                    || crate::input::edit::motion::reovim_cursor_up(1, false) == 0
                {
                    break;
                }
                check_moved(WindowRef::from_raw_unchecked(current()));
                *flags(WindowRef::from_raw_unchecked(current())) |= 128;
            }
        }
        if moved {
            *WindowRef::from_raw_unchecked(current()).field(win::VIEWPORT_INVALID) = true;
        }
        correct_sms(WindowRef::from_raw_unchecked(current()));
        if (*position(WindowRef::from_raw_unchecked(current()))).line != line {
            let cur_ref = WindowRef::from_raw_unchecked(current());
            advance(cur_ref, cur_ref.read(win::CURSWANT));
        }
        redraw(current(), 10);
    }
}
fn overlap(dir: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let minimum = WindowRef::from_raw_unchecked(current()).read(win::VIEW_HEIGHT) - 2;
        reovim_validate_botline_win(current());
        if (dir == -1 && WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) == 1)
            || (dir == 1
                && WindowRef::from_raw_unchecked(current()).read(win::BOTLINE)
                    > BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf())
                        .read(buf::LINES))
        {
            return minimum + 2;
        }
        let mut lo = LineOffset {
            line: if dir == 1 {
                WindowRef::from_raw_unchecked(current()).read(win::BOTLINE)
            } else {
                WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) - 1
            },
            filler: 0,
            height: 0,
        };
        lo.filler = plines::reovim_win_get_fill(current(), lo.line + i32::from(dir == -1))
            - if dir == 1 {
                WindowRef::from_raw_unchecked(current()).read(win::FILLER_ROWS)
            } else {
                WindowRef::from_raw_unchecked(current()).read(win::TOPFILL)
            };
        lo.height = if lo.filler > 0 {
            1
        } else {
            plines::reovim_plines_win_nofill(current(), lo.line, true)
        };
        let h1 = lo.height;
        if h1 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(WindowRef::from_raw_unchecked(current()), &mut lo, true);
        } else {
            forwards(WindowRef::from_raw_unchecked(current()), &mut lo);
        }
        let h2 = lo.height;
        if h2 == i32::MAX || h2 + h1 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(WindowRef::from_raw_unchecked(current()), &mut lo, true);
        } else {
            forwards(WindowRef::from_raw_unchecked(current()), &mut lo);
        }
        let h3 = lo.height;
        if h3 == i32::MAX || h3 + h2 > minimum {
            return minimum + 2;
        }
        if dir == 1 {
            backwards(WindowRef::from_raw_unchecked(current()), &mut lo, true);
        } else {
            forwards(WindowRef::from_raw_unchecked(current()), &mut lo);
        }
        let h4 = lo.height;
        if h4 == i32::MAX || h4 + h3 + h2 > minimum || h3 + h2 + h1 > minimum {
            minimum + 1
        } else {
            minimum
        }
    }
}
fn smooth(dir: i32, mut count: i32, curscount: &mut i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live `win_T`.
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let sms = WindowRef::from_raw_unchecked(current()).read(win::SMOOTHSCROLL);
        let skip = WindowRef::from_raw_unchecked(current()).read(win::SKIPCOL);
        let top = WindowRef::from_raw_unchecked(current()).read(win::TOPLINE);
        let fill = WindowRef::from_raw_unchecked(current()).read(win::TOPFILL);
        *WindowRef::from_raw_unchecked(current()).field(win::SMOOTHSCROLL) = 1;
        scroll_redraw(dir == 1, count);
        if sms == 0 && WindowRef::from_raw_unchecked(current()).read(win::SKIPCOL) > 0 {
            let mut fixdir = dir;
            if i64::from(WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) - top).abs()
                > i64::from(dir == -1)
            {
                fixdir = -dir;
            }
            let width1 = WindowRef::from_raw_unchecked(current()).read(win::VIEW_WIDTH)
                - col_off(WindowRef::from_raw_unchecked(current()));
            let width2 = width1 + col_off2(WindowRef::from_raw_unchecked(current()));
            count = 1
                + (WindowRef::from_raw_unchecked(current()).read(win::SKIPCOL) - width1 - 1)
                    / width2;
            if fixdir == 1 {
                count = 1
                    + (plines::reovim_linetabsize_eol(
                        current(),
                        WindowRef::from_raw_unchecked(current()).read(win::TOPLINE),
                    ) - WindowRef::from_raw_unchecked(current()).read(win::SKIPCOL)
                        - width1
                        + width2
                        - 1)
                        / width2;
            }
            scroll_redraw(fixdir == 1, count);
            *curscount += count * if fixdir == dir { 1 } else { -1 };
        }
        *WindowRef::from_raw_unchecked(current()).field(win::SMOOTHSCROLL) = sms;
        WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) != top
            || WindowRef::from_raw_unchecked(current()).read(win::TOPFILL) != fill
            || WindowRef::from_raw_unchecked(current()).read(win::SKIPCOL) != skip
    }
}
pub fn reovim_scroll_redraw(direction: i32, count: i32) {
    scroll_redraw(direction != 0, count);
}
fn halfway(win: WindowRef, atend: bool, prefer_above: bool) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; viewport and fold state are live.
    unsafe {
        let old_top = win.read(win::TOPLINE);
        let mut lo = LineOffset {
            line: (*position(win)).line,
            filler: 0,
            height: 0,
        };
        let mut bo = LineOffset {
            line: lo.line,
            filler: 0,
            height: 0,
        };
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            lo.line,
            &mut lo.line,
            &mut bo.line,
        );
        let mut used = plines::reovim_plines_win_nofill(w, lo.line, true);
        let mut top = lo.line;
        let mut skip = 0;
        let sms = win.read(win::WRAP) != 0 && win.read(win::SMOOTHSCROLL) != 0;
        let mut want = 0;
        if sms {
            if atend {
                want = (win.read(win::VIEW_HEIGHT) - used) / 2;
                used = 0;
            } else {
                want = win.read(win::VIEW_HEIGHT);
            }
        }
        let mut fill = 0;
        while top > 1 {
            if sms {
                backwards(win, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                used += lo.height;
                if !atend
                    && bo.line
                        < BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast())
                            .read(buf::LINES)
                {
                    forwards(win, &mut bo);
                    used += bo.height;
                }
                if used > want {
                    if used - lo.height < want {
                        top = lo.line;
                        fill = lo.filler;
                        skip = reovim_skipcol_from_plines(win, used - want);
                    }
                    break;
                }
                top = lo.line;
                fill = lo.filler;
                continue;
            }
            let mut done = false;
            let (mut above, mut below) = (0, 0);
            for round in 1..=2 {
                if if prefer_above {
                    round == 2 && below < above
                } else {
                    round == 1 && below <= above
                } {
                    if bo.line
                        < BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast())
                            .read(buf::LINES)
                    {
                        forwards(win, &mut bo);
                        used += bo.height;
                        if used > win.read(win::VIEW_HEIGHT) {
                            done = true;
                            break;
                        }
                        below += bo.height;
                    } else {
                        below += 1;
                        if atend {
                            used += 1;
                        }
                    }
                }
                if if prefer_above {
                    round == 1 && below >= above
                } else {
                    round == 1 && below > above
                } {
                    backwards(win, &mut lo, true);
                    if lo.height == i32::MAX {
                        used = i32::MAX;
                    } else {
                        used += lo.height;
                    }
                    if used > win.read(win::VIEW_HEIGHT) {
                        done = true;
                        break;
                    }
                    above += lo.height;
                    top = lo.line;
                    fill = lo.filler;
                }
            }
            if done {
                break;
            }
        }
        if !crate::value::window::eval_retired::reovim_window_folding(
            w,
            top,
            win.field(win::TOPLINE),
            ptr::null_mut(),
        ) && (win.read(win::TOPLINE) != top || skip != 0 || win.read(win::SKIPCOL) != 0)
        {
            *win.field(win::TOPLINE) = top;
            if skip != 0 {
                *win.field(win::SKIPCOL) = skip;
                redraw(w, 40);
            } else if sms {
                reset_skip(win);
            }
        }
        *win.field(win::TOPFILL) = fill;
        if old_top > win.read(win::TOPLINE) + win.read(win::VIEW_HEIGHT) {
            *win.field(win::BOTFILL) = false;
        }
        reovim_check_topfill(w, false);
        *flags(win) &= !(1 | 16 | 32 | 64);
        *flags(win) |= 128;
    }
}
fn cursor_top(win: WindowRef, min_scroll: i32, always: bool) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; viewport and buffer state are live.
    unsafe {
        let old_top = win.read(win::TOPLINE);
        let old_skip = win.read(win::SKIPCOL);
        let old_fill = win.read(win::TOPFILL);
        let mut off = crate::options::reovim_get_scrolloff_value(w);
        if *mouse_dragging_ptr() > 0 {
            off = i64::from(*mouse_dragging_ptr() - 1);
        }
        validate_height(win);
        let mut scrolled = 0;
        let mut used = win.read(win::CLINE_HEIGHT);
        if (*position(win)).line < win.read(win::TOPLINE) {
            scrolled = used;
        }
        let (mut top, mut bot) = (0, 0);
        if crate::value::window::eval_retired::reovim_window_folding(
            w,
            (*position(win)).line,
            &mut top,
            &mut bot,
        ) {
            top -= 1;
            bot += 1;
        } else {
            top = (*position(win)).line - 1;
            bot = (*position(win)).line + 1;
        }
        let mut new_top = top + 1;
        let mut extra = plines::reovim_win_get_fill(w, (*position(win)).line);
        while top > 0 {
            let n = plines::reovim_plines_win_nofill(w, top, true);
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                top,
                &mut top,
                ptr::null_mut(),
            );
            if top < win.read(win::TOPLINE) {
                scrolled += n;
            }
            if (new_top >= win.read(win::TOPLINE) || scrolled > min_scroll)
                && i64::from(extra) >= off
            {
                break;
            }
            used += n;
            if i64::from(extra + n) <= off
                && bot
                    < BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
            {
                used +=
                    plines::reovim_plines_win_full(w, bot, &mut bot, ptr::null_mut(), true, true);
            }
            if used > win.read(win::VIEW_HEIGHT) {
                break;
            }
            extra += n;
            new_top = top;
            top -= 1;
            bot += 1;
        }
        if used > win.read(win::VIEW_HEIGHT) {
            halfway(win, false, false);
        } else {
            if new_top < win.read(win::TOPLINE) || always {
                *win.field(win::TOPLINE) = new_top;
            }
            *win.field(win::TOPLINE) = win.read(win::TOPLINE).min((*position(win)).line);
            *win.field(win::TOPFILL) = plines::reovim_win_get_fill(w, win.read(win::TOPLINE));
            if win.read(win::TOPFILL) > 0 && i64::from(extra) > off {
                *win.field(win::TOPFILL) -= extra - off as i32;
                *win.field(win::TOPFILL) = win.read(win::TOPFILL).max(0);
            }
            reovim_check_topfill(w, false);
            if win.read(win::TOPLINE) != old_top {
                reset_skip(win);
            } else if win.read(win::TOPLINE) == (*position(win)).line {
                validate_vcol(win);
                if win.read(win::SKIPCOL) >= win.read(win::VIRTUAL_COLUMN) {
                    reset_skip(win);
                }
            }
            if win.read(win::TOPLINE) != old_top
                || win.read(win::SKIPCOL) != old_skip
                || win.read(win::TOPFILL) != old_fill
            {
                *flags(win) &= !(1 | 16 | 32 | 64);
            }
            *flags(win) |= 128;
            *win.field(win::VIEWPORT_INVALID) = true;
        }
    }
}
scroll!(reovim_scroll_cursor_top,(w:*mut c_void,min_scroll:i32,always:i32)->(),s,{cursor_top(WindowRef::from_raw_unchecked(w),min_scroll,always!=0)});
scroll!(reovim_scroll_cursor_halfway,(w:*mut c_void,atend:bool,prefer_above:bool)->(),s,{halfway(WindowRef::from_raw_unchecked(w),atend,prefer_above)});
fn page(
    dir: i32,
    mut count: i32,
    half: bool,
    operator: Option<&mut crate::input::buffer::OperatorArguments>,
    command: Option<&mut crate::cursor::mouse::control::Command>,
) -> i32 {
    let operator = operator.map_or(ptr::null_mut(), |o| {
        (o as *mut crate::input::buffer::OperatorArguments).cast()
    });
    let command = command.map_or(ptr::null_mut(), |c| {
        (c as *mut crate::cursor::mouse::control::Command).cast()
    });
    // SAFETY: Caller passes valid `oparg_T`/`cmdarg_T` scratch refs; `curwin` is live.
    unsafe {
        let current = || *crate::value::window::host::current_win();
        let mut moved = false;
        let length = BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf())
            .read(buf::LINES);
        let old_col = (*position(WindowRef::from_raw_unchecked(current()))).col;
        let old_want = WindowRef::from_raw_unchecked(current()).read(win::CURSWANT);
        let old_line = (*position(WindowRef::from_raw_unchecked(current()))).line;
        if half {
            if count != 0 {
                *WindowRef::from_raw_unchecked(current()).field(win::SCROLL) = i64::from(
                    WindowRef::from_raw_unchecked(current())
                        .read(win::VIEW_HEIGHT)
                        .min(count),
                );
            }
            count = WindowRef::from_raw_unchecked(current())
                .read(win::VIEW_HEIGHT)
                .min(WindowRef::from_raw_unchecked(current()).read(win::SCROLL) as i32);
            let mut curscount = count;
            if dir == 1
                && (WindowRef::from_raw_unchecked(current()).read(win::TOPLINE)
                    + WindowRef::from_raw_unchecked(current()).read(win::VIEW_HEIGHT)
                    + count
                    > length
                    || reovim_display::decoration_lifecycle::reovim_win_lines_concealed(current()))
            {
                let mut n = correct_topline(
                    WindowRef::from_raw_unchecked(current()),
                    WindowRef::from_raw_unchecked(current()).read(win::TOPLINE),
                    None,
                    false,
                    None,
                );
                if n - count < WindowRef::from_raw_unchecked(current()).read(win::VIEW_HEIGHT)
                    && WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) < length
                {
                    n += plines::reovim_plines_m_win(
                        current(),
                        WindowRef::from_raw_unchecked(current()).read(win::TOPLINE) + 1,
                        length,
                        WindowRef::from_raw_unchecked(current()).read(win::VIEW_HEIGHT) + count,
                    );
                }
                if n < WindowRef::from_raw_unchecked(current()).read(win::VIEW_HEIGHT) + count {
                    count = n - WindowRef::from_raw_unchecked(current()).read(win::VIEW_HEIGHT);
                }
            }
            if count > 0 {
                moved = smooth(dir, count, &mut curscount);
                (*position(WindowRef::from_raw_unchecked(current()))).line = old_line;
                (*position(WindowRef::from_raw_unchecked(current()))).col = old_col;
                *WindowRef::from_raw_unchecked(current()).field(win::CURSWANT) = old_want;
            }
            if WindowRef::from_raw_unchecked(current()).read(win::WRAP) != 0 {
                let _ = super::retired::nv_screengo(operator, dir, curscount, true);
            } else if dir == 1 {
                crate::input::edit::motion::reovim_cursor_down_inner(current(), curscount, true);
            } else {
                crate::input::edit::motion::reovim_cursor_up_inner(current(), curscount, true);
            }
        } else {
            let window = *crate::value::window::host::window_option();
            count *= if *crate::value::window::host::first_win()
                == *crate::value::window::host::last_win()
                && window > 0
                && window < i64::from(*crate::value::window::host::rows() - 1)
            {
                (window as i32 - 2).max(1)
            } else {
                overlap(dir)
            };
            moved = smooth(dir, count, &mut count);
            if moved {
                reovim_validate_botline_win(current());
                let n = if dir == 1 {
                    WindowRef::from_raw_unchecked(current()).read(win::TOPLINE)
                } else {
                    WindowRef::from_raw_unchecked(current()).read(win::BOTLINE) - 1
                };
                (*position(WindowRef::from_raw_unchecked(current()))).line = n.max(1);
            }
        }
        if crate::options::reovim_get_scrolloff_value(current()) > 0 {
            correct(WindowRef::from_raw_unchecked(current()));
        }
        super::retired::foldAdjustCursor(current());
        moved = moved
            || old_col != (*position(WindowRef::from_raw_unchecked(current()))).col
            || old_line != (*position(WindowRef::from_raw_unchecked(current()))).line;
        if !moved {
            crate::input::buffer::retired::beep_flush();
        } else if WindowRef::from_raw_unchecked(current()).read(win::SMOOTHSCROLL) == 0 {
            crate::input::edit::motion::reovim_beginline(2 | 4);
        } else if *crate::value::window::host::start_of_line() != 0 {
            super::retired::nv_g_home_m_cmd(command);
        }
        i32::from(moved)
    }
}
scroll!(reovim_pagescroll,(dir:i32,count:i32,half:bool,operator:*mut c_void,command:*mut c_void)->i32,s,{page(dir,count,half,operator.cast::<crate::input::buffer::OperatorArguments>().as_mut(),command.cast::<crate::cursor::mouse::control::Command>().as_mut())});
/// Safe current-window entry point for page scrolling without raw scratch pointers.
pub(crate) fn pagescroll_curwin(dir: i32, count: i32, half: bool) -> i32 {
    let mut operator = crate::cursor::mouse::control::empty_operator_arguments();
    let mut command = crate::cursor::mouse::control::Command::empty();
    command.operator = &raw mut operator;
    page(dir, count, half, Some(&mut operator), Some(&mut command))
}
fn cursor_bot(win: WindowRef, min_scroll: i32, set_topbot: bool) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; viewport and buffer state are live.
    unsafe {
        let old_top = win.read(win::TOPLINE);
        let old_skip = win.read(win::SKIPCOL);
        let old_fill = win.read(win::TOPFILL);
        let old_bot = win.read(win::BOTLINE);
        let old_valid = *flags(win);
        let old_empty = win.read(win::EMPTY_ROWS);
        let cln = (*position(win)).line;
        let sms = win.read(win::WRAP) != 0 && win.read(win::SMOOTHSCROLL) != 0;
        let mut lo = LineOffset {
            line: 0,
            filler: 0,
            height: 0,
        };
        if set_topbot {
            let mut used = 0;
            let mut last = cln;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                cln,
                ptr::null_mut(),
                &mut last,
            );
            *win.field(win::BOTLINE) = last + 1;
            lo.line = last + 1;
            loop {
                backwards(win, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                if used + lo.height > win.read(win::VIEW_HEIGHT) {
                    if sms && used < win.read(win::VIEW_HEIGHT) {
                        let offset = used + lo.height - win.read(win::VIEW_HEIGHT);
                        used = win.read(win::VIEW_HEIGHT);
                        *win.field(win::TOPFILL) = lo.filler;
                        *win.field(win::TOPLINE) = lo.line;
                        *win.field(win::SKIPCOL) = reovim_skipcol_from_plines(win, offset);
                    }
                    break;
                }
                *win.field(win::TOPFILL) = lo.filler;
                *win.field(win::TOPLINE) = lo.line;
                used += lo.height;
            }
            empty_rows(win, used);
            *flags(win) |= 32 | 64;
            if win.read(win::TOPLINE) != old_top
                || win.read(win::TOPFILL) != old_fill
                || win.read(win::SKIPCOL) != old_skip
                || win.read(win::SKIPCOL) != 0
            {
                *flags(win) &= !(1 | 16);
                if win.read(win::SKIPCOL) != old_skip {
                    redraw(w, 40);
                } else {
                    reset_skip(win);
                }
            }
        } else {
            reovim_validate_botline_win(w);
        }
        let mut used = plines::reovim_plines_win_nofill(w, cln, true);
        let mut scrolled = 0;
        if cln >= win.read(win::BOTLINE) {
            scrolled = used;
            if cln == win.read(win::BOTLINE) {
                scrolled -= win.read(win::EMPTY_ROWS);
            }
            if sms {
                let mut top_rows =
                    plines::reovim_plines_win_nofill(w, win.read(win::TOPLINE), false);
                let width1 = win.read(win::VIEW_WIDTH) - col_off(win);
                if width1 > 0 {
                    let width2 = width1 + col_off2(win);
                    let skip = win.read(win::SKIPCOL);
                    let skip_rows = if skip > width1 {
                        (skip - width1) / width2 + 1
                    } else {
                        i32::from(skip > 0)
                    };
                    top_rows -= skip_rows;
                    if top_rows > win.read(win::VIEW_HEIGHT) {
                        scrolled += top_rows - win.read(win::VIEW_HEIGHT);
                    }
                }
            }
        }
        let mut bo = LineOffset {
            line: 0,
            filler: 0,
            height: 0,
        };
        if !crate::value::window::eval_retired::reovim_window_folding(
            w,
            (*position(win)).line,
            &mut lo.line,
            &mut bo.line,
        ) {
            lo.line = cln;
            bo.line = cln;
        }
        lo.filler = 0;
        bo.filler = 0;
        let fill_below =
            plines::reovim_win_get_fill(w, win.read(win::BOTLINE)) - win.read(win::FILLER_ROWS);
        let mut extra = 0;
        let so = crate::options::reovim_get_scrolloff_value(w);
        let wanted = || {
            if *mouse_dragging_ptr() > 0 {
                i64::from(*mouse_dragging_ptr() - 1)
            } else {
                so
            }
        };
        while lo.line > 1 {
            if (((scrolled <= 0 || scrolled >= min_scroll) && i64::from(extra) >= wanted())
                || bo.line + 1
                    > BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES))
                && lo.line <= win.read(win::BOTLINE)
                && (lo.line < win.read(win::BOTLINE) || lo.filler >= fill_below)
            {
                break;
            }
            let previous = lo.line;
            backwards(win, &mut lo, true);
            if lo.height == i32::MAX {
                used = i32::MAX;
            } else {
                used += lo.height;
            }
            if used > win.read(win::VIEW_HEIGHT) {
                break;
            }
            if lo.line >= win.read(win::BOTLINE)
                && (lo.line > win.read(win::BOTLINE) || lo.filler <= fill_below)
            {
                scrolled += lo.height;
                if lo.line == win.read(win::BOTLINE)
                    && previous
                        > reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )
                        .read(win::BOTLINE)
                {
                    scrolled -= win.read(win::EMPTY_ROWS);
                }
            }
            if bo.line
                < BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
            {
                let previous = bo.line;
                forwards(win, &mut bo);
                used += bo.height;
                if used > win.read(win::VIEW_HEIGHT) {
                    break;
                }
                if i64::from(extra) < wanted() || scrolled < min_scroll {
                    extra += bo.height;
                    if bo.line >= win.read(win::BOTLINE)
                        || (bo.line + 1 == win.read(win::BOTLINE)
                            && bo.filler > win.read(win::FILLER_ROWS))
                    {
                        scrolled += bo.height;
                        if bo.line
                            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            )
                            .read(win::BOTLINE)
                            && previous
                                < reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                    *crate::value::window::host::current_win(),
                                )
                                .read(win::BOTLINE)
                        {
                            scrolled -= win.read(win::EMPTY_ROWS);
                        }
                    }
                }
            }
        }
        let line_count = if scrolled <= 0 {
            0
        } else if used > win.read(win::VIEW_HEIGHT) {
            used
        } else {
            let mut count = 0;
            bo.filler = win.read(win::TOPFILL);
            bo.line = win.read(win::TOPLINE) - 1;
            let mut n = 0;
            while n < scrolled && bo.line < win.read(win::BOTLINE) {
                forwards(win, &mut bo);
                n += bo.height;
                count += 1;
            }
            if n < scrolled { 9999 } else { count }
        };
        if line_count >= win.read(win::VIEW_HEIGHT) && line_count > min_scroll {
            halfway(win, false, true);
        } else if line_count > 0 {
            up(win, if sms { scrolled } else { line_count }, true);
        }
        if win.read(win::TOPLINE) == old_top && win.read(win::SKIPCOL) == old_skip && set_topbot {
            *win.field(win::BOTLINE) = old_bot;
            *win.field(win::EMPTY_ROWS) = old_empty;
            *flags(win) = old_valid;
        }
        *flags(win) |= 128;
        *win.field(win::VIEWPORT_INVALID) = true;
        if set_topbot {
            correct_sms(win);
        }
    }
}
scroll!(reovim_scroll_cursor_bot,(w:*mut c_void,min_scroll:i32,set_topbot:bool)->(),s,{cursor_bot(WindowRef::from_raw_unchecked(w),min_scroll,set_topbot)});
fn update_top(win: WindowRef) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; viewport and buffer state are live.
    unsafe {
        let mut check_bot = false;
        let local = win.field(win::SCROLLOFF);
        let so = if *local >= 0 {
            local
        } else {
            crate::options::host::global_scrolloff().cast_mut()
        };
        let saved = *so;
        if reovim_base::editor_globals::skip_update_topline() {
            return;
        }
        if (*crate::startup::globals_retired::default_grid
            .get()
            .cast::<crate::value::abi_types::ScreenGrid>())
        .chars
        .is_null()
            || win.read(win::VIEW_HEIGHT) == 0
        {
            crate::cursor::reovim_check_cursor_lnum(w);
            *win.field(win::TOPLINE) = (*position(win)).line;
            *win.field(win::BOTLINE) = win.read(win::TOPLINE);
            *win.field(win::VIEWPORT_INVALID) = true;
            *win.field(win::SCROLLBIND_POS) = 1;
            return;
        }
        check_moved(win);
        if *flags(win) & 128 != 0 {
            return;
        }
        if *mouse_dragging_ptr() > 0 {
            *so = i64::from(*mouse_dragging_ptr() - 1);
        }
        let old_top = win.read(win::TOPLINE);
        let old_fill = win.read(win::TOPFILL);
        let b = win.read(win::BUFFER).cast();
        if BufferRef::from_raw_unchecked(b).read(buf::LINES) == 1
            && *crate::storage::memline::reovim_ml_get_buf(b, 1) == 0
        {
            if win.read(win::TOPLINE) != 1 {
                redraw(w, 40);
            }
            *win.field(win::TOPLINE) = 1;
            *win.field(win::BOTLINE) = 2;
            *win.field(win::SKIPCOL) = 0;
            *flags(win) |= 32 | 64;
            *win.field(win::VIEWPORT_INVALID) = true;
            *win.field(win::SCROLLBIND_POS) = 1;
        } else {
            let mut check_top = false;
            if win.read(win::TOPLINE) > 1 || win.read(win::SKIPCOL) > 0 {
                if (*position(win)).line < win.read(win::TOPLINE) || top_offset(win) {
                    check_top = true;
                } else if win.read(win::SKIPCOL) > 0
                    && (*position(win)).line == win.read(win::TOPLINE)
                {
                    let mut col = 0;
                    plines::reovim_getvvcol(
                        w,
                        position(win),
                        &mut col,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
                    let overlap = marker(win, -1);
                    if win.read(win::SKIPCOL) + overlap > col {
                        check_top = true;
                    }
                }
            }
            if !check_top
                && win.read(win::TOPFILL) > plines::reovim_win_get_fill(w, win.read(win::TOPLINE))
            {
                check_top = true;
            }
            if check_top {
                let half = (win.read(win::VIEW_HEIGHT) / 2 - 1).max(2);
                let mut n = 0i64;
                if reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w) {
                    let mut line = (*position(win)).line;
                    while i64::from(line) < i64::from(win.read(win::TOPLINE)) + *so {
                        if line
                            >= BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast())
                                .read(buf::LINES)
                        {
                            break;
                        }
                        n += i64::from(
                            !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                                w, line, false,
                            ),
                        );
                        if n >= i64::from(half) {
                            break;
                        }
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            line,
                            ptr::null_mut(),
                            &mut line,
                        );
                        line += 1;
                    }
                } else {
                    n = i64::from(win.read(win::TOPLINE)) + *so - i64::from((*position(win)).line);
                }
                if n >= i64::from(half) {
                    halfway(win, false, false);
                } else {
                    cursor_top(win, reovim_scrolljump_value(win), false);
                    check_bot = true;
                }
            } else {
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    win.read(win::TOPLINE),
                    win.field(win::TOPLINE),
                    ptr::null_mut(),
                );
                check_bot = true;
            }
        }
        if check_bot {
            if *flags(win) & 64 == 0 {
                reovim_validate_botline_win(w);
            }
            if win.read(win::BOTLINE)
                <= BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
            {
                if (*position(win)).line < win.read(win::BOTLINE) {
                    if i64::from((*position(win)).line) >= i64::from(win.read(win::BOTLINE)) - *so
                        || reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w)
                    {
                        let mut n = win.read(win::EMPTY_ROWS);
                        let mut lo = LineOffset {
                            line: (*position(win)).line,
                            filler: 0,
                            height: 0,
                        };
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            lo.line,
                            ptr::null_mut(),
                            &mut lo.line,
                        );
                        n += win.read(win::FILLER_ROWS);
                        while lo.line < win.read(win::BOTLINE)
                            && (lo.line + 1 < win.read(win::BOTLINE) || lo.filler == 0)
                        {
                            n += lo.height;
                            if i64::from(n) >= *so {
                                break;
                            }
                            forwards(win, &mut lo);
                        }
                        if i64::from(n) >= *so {
                            check_bot = false;
                        }
                    } else {
                        check_bot = false;
                    }
                }
                if check_bot {
                    let mut n = 0i64;
                    if reovim_display::decoration_lifecycle::reovim_win_lines_concealed(w) {
                        let mut line = (*position(win)).line;
                        while i64::from(line) >= i64::from(win.read(win::BOTLINE)) - *so {
                            if line <= 0 {
                                break;
                            }
                            n += i64::from(
                                !crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                                    w,
                                    line - 1,
                                    false,
                                ),
                            );
                            if n > i64::from(win.read(win::VIEW_HEIGHT) + 1) {
                                break;
                            }
                            crate::value::window::eval_retired::reovim_window_folding(
                                w,
                                line,
                                &mut line,
                                ptr::null_mut(),
                            );
                            line -= 1;
                        }
                    } else {
                        n = i64::from((*position(win)).line - win.read(win::BOTLINE) + 1) + *so;
                    }
                    if n <= i64::from(win.read(win::VIEW_HEIGHT) + 1) {
                        cursor_bot(win, reovim_scrolljump_value(win), false);
                    } else {
                        halfway(win, false, false);
                    }
                }
            }
        }
        *flags(win) |= 128;
        *win.field(win::VIEWPORT_INVALID) = true;
        anchored(w);
        if win.read(win::TOPLINE) != old_top || win.read(win::TOPFILL) != old_fill {
            reovim_base::editor_globals::set_dollar_vcol(-1);
            redraw(w, 10);
            if win.read(win::SMOOTHSCROLL) == 0 {
                reset_skip(win);
            } else if win.read(win::SKIPCOL) != 0 {
                redraw(w, 35);
            }
            if (*position(win)).line == win.read(win::TOPLINE) {
                columns_win(win, true);
            }
        }
        *so = saved;
    }
}
scroll!(reovim_update_topline,(w:*mut c_void)->(),s,{update_top(WindowRef::from_raw_unchecked(w))});
/// Safe `WindowRef` entry point for updating a window's topline.
pub(crate) fn update_topline_win(win: WindowRef) {
    update_top(win);
}
pub(super) fn columns_win(win: WindowRef, may_scroll: bool) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; cursor and viewport state are live.
    unsafe {
        update_top(win);
        if *flags(win) & 16 == 0 {
            cursor_rows(win);
        }
        let (mut start, mut end) = (0, 0);
        if win.read(win::CLINE_FOLDED) {
            start = win.read(win::LEFTCOL);
            *win.field(win::VIRTUAL_COLUMN) = start;
            end = start;
        } else {
            plines::reovim_getvvcol(
                w,
                position(win),
                &mut start,
                win.field(win::VIRTUAL_COLUMN),
                &mut end,
            );
        }
        if start > reovim_base::editor_globals::dollar_vcol() {
            reovim_base::editor_globals::set_dollar_vcol(-1);
        }
        let mut extra = col_off(win);
        *win.field(win::WCOL) = win.read(win::VIRTUAL_COLUMN) + extra;
        end += extra;
        *win.field(win::WROW) = win.read(win::CLINE_ROW);
        let width1 = win.read(win::VIEW_WIDTH) - extra;
        let mut width2 = 0;
        let mut did_sub = false;
        if width1 <= 0 {
            *win.field(win::WCOL) = win.read(win::VIEW_WIDTH) - 1;
            *win.field(win::WROW) = win.read(win::VIEW_HEIGHT)
                - 1
                - if win.read(win::WRAP) != 0 {
                    0
                } else {
                    win.read(win::EMPTY_ROWS)
                };
        } else if win.read(win::WRAP) != 0 && win.read(win::VIEW_WIDTH) != 0 {
            width2 = width1 + col_off2(win);
            let skip = win.read(win::SKIPCOL);
            if (*position(win)).line == win.read(win::TOPLINE)
                && skip > 0
                && win.read(win::WCOL) >= skip
            {
                *win.field(win::WCOL) -= if skip <= width1 {
                    width2
                } else {
                    width2 * ((skip - width1) / width2 + 1)
                };
                did_sub = true;
            }
            if win.read(win::WCOL) >= win.read(win::VIEW_WIDTH) {
                let n = (win.read(win::WCOL) - win.read(win::VIEW_WIDTH)) / width2 + 1;
                *win.field(win::WCOL) -= n * width2;
                *win.field(win::WROW) += n;
            }
        } else if may_scroll && !win.read(win::CLINE_FOLDED) {
            let siso = crate::options::lifecycle::reovim_get_sidescrolloff_value(w);
            let left = i64::from(start - win.read(win::LEFTCOL)) - siso;
            let right = i64::from(end - win.read(win::LEFTCOL))
                - (i64::from(win.read(win::VIEW_WIDTH)) - siso)
                + 1;
            if left < 0 || right > 0 {
                let mut diff = if left < 0 { -left } else { right };
                let new_left =
                    if *side_scroll_ptr() == 0 || diff >= i64::from(width1 / 2) || right >= left {
                        win.read(win::WCOL) - extra - width1 / 2
                    } else {
                        if diff < *side_scroll_ptr() {
                            diff = *side_scroll_ptr();
                        }
                        if left < 0 {
                            win.read(win::LEFTCOL) - diff as i32
                        } else {
                            win.read(win::LEFTCOL) + diff as i32
                        }
                    }
                    .max(0);
                if new_left != win.read(win::LEFTCOL) {
                    *win.field(win::LEFTCOL) = new_left;
                    anchored(w);
                    redraw(w, 40);
                }
            }
            *win.field(win::WCOL) -= win.read(win::LEFTCOL);
        } else if win.read(win::WCOL) > win.read(win::LEFTCOL) {
            *win.field(win::WCOL) -= win.read(win::LEFTCOL);
        } else {
            *win.field(win::WCOL) = 0;
        }
        *win.field(win::WROW) += if (*position(win)).line == win.read(win::TOPLINE) {
            win.read(win::TOPFILL)
        } else {
            plines::reovim_win_get_fill(w, (*position(win)).line)
        };
        let mut plines = 0;
        let so = crate::options::reovim_get_scrolloff_value(w);
        let previous = win.read(win::SKIPCOL);
        let past = win.read(win::WROW) >= win.read(win::VIEW_HEIGHT)
            || ((previous > 0
                || i64::from(win.read(win::WROW)) + so >= i64::from(win.read(win::VIEW_HEIGHT)))
                && {
                    plines = plines::reovim_plines_win_nofill(w, (*position(win)).line, false);
                    plines > win.read(win::VIEW_HEIGHT)
                });
        if past
            && win.read(win::VIEW_HEIGHT) != 0
            && (*position(win)).line == win.read(win::TOPLINE)
            && width2 > 0
            && win.read(win::VIEW_WIDTH) != 0
        {
            extra = 0;
            if i64::from(win.read(win::SKIPCOL)) + so * i64::from(width2)
                > i64::from(win.read(win::VIRTUAL_COLUMN))
            {
                extra = 1;
            }
            if plines == 0 {
                plines = plines::reovim_plines_win(w, (*position(win)).line, false);
            }
            plines -= 1;
            let mut n = if i64::from(plines) > i64::from(win.read(win::WROW)) + so {
                (i64::from(win.read(win::WROW)) + so) as i32
            } else {
                plines
            };
            if i64::from(n)
                >= i64::from(win.read(win::VIEW_HEIGHT) + win.read(win::SKIPCOL) / width2) - so
            {
                extra += 2;
            }
            if extra == 3 || i64::from(win.read(win::VIEW_HEIGHT)) <= so * 2 {
                n = win.read(win::VIRTUAL_COLUMN) / width2;
                n = if n > win.read(win::VIEW_HEIGHT) / 2 {
                    n - win.read(win::VIEW_HEIGHT) / 2
                } else {
                    0
                };
                n = n.min(plines - win.read(win::VIEW_HEIGHT) + 1);
                *win.field(win::SKIPCOL) = if n > 0 { width1 + (n - 1) * width2 } else { 0 };
            } else if extra == 1 {
                extra = ((i64::from(win.read(win::SKIPCOL)) + so * i64::from(width2)
                    - i64::from(win.read(win::VIRTUAL_COLUMN))
                    + i64::from(width2 - 1))
                    / i64::from(width2)) as i32;
                if extra > 0 {
                    if extra * width2 > win.read(win::SKIPCOL) {
                        extra = win.read(win::SKIPCOL) / width2;
                    }
                    *win.field(win::SKIPCOL) -= extra * width2;
                }
            } else if extra == 2 {
                end = (n - win.read(win::VIEW_HEIGHT) + 1) * width2;
                while end > win.read(win::VIRTUAL_COLUMN) {
                    end -= width2;
                }
                *win.field(win::SKIPCOL) = win.read(win::SKIPCOL).max(end);
            }
            *win.field(win::WROW) -= if did_sub {
                (win.read(win::SKIPCOL) - previous) / width2
            } else {
                win.read(win::SKIPCOL) / width2
            };
            if win.read(win::WROW) >= win.read(win::VIEW_HEIGHT) {
                extra = win.read(win::WROW) - win.read(win::VIEW_HEIGHT) + 1;
                *win.field(win::SKIPCOL) += extra * width2;
                *win.field(win::WROW) -= extra;
            }
            extra = (previous - win.read(win::SKIPCOL)) / width2;
            if !(*win
                .field(win::GRIDVIEW)
                .cast::<crate::value::abi_types::GridView>())
            .target
            .is_null()
            {
                crate::upcalls_l6_screen::reovim_upcall_l6s_win_scroll_lines(w, 0, extra);
            }
        } else if win.read(win::SMOOTHSCROLL) == 0 {
            *win.field(win::SKIPCOL) = 0;
        }
        if previous != win.read(win::SKIPCOL) {
            redraw(w, 35);
        }
        redraw_column(win);
        *win.field(win::VALID_LEFTCOL) = win.read(win::LEFTCOL);
        *win.field(win::VALID_SKIPCOL) = win.read(win::SKIPCOL);
        *flags(win) |= 2 | 1 | 4;
    }
}
scroll!(reovim_curs_columns,(w:*mut c_void,may_scroll:i32)->(),s,{columns_win(WindowRef::from_raw_unchecked(w),may_scroll!=0)});

pub use reovim_curs_columns as curs_columns;
pub(crate) use reovim_update_topline as update_topline;

#[cfg(test)]
mod scroll_safe_tests {
    use super::CursorbindState;
    use crate::value::mbyte::Position;

    #[test]
    fn cursorbind_state_detects_window_and_position_changes() {
        let mut st = CursorbindState::empty();
        let w1 = core::ptr::without_provenance_mut::<core::ffi::c_void>(0x1000);
        let w2 = core::ptr::without_provenance_mut::<core::ffi::c_void>(0x2000);
        let p1 = Position {
            line: 5,
            col: 2,
            extra: 0,
        };
        let p2 = Position {
            line: 5,
            col: 3,
            extra: 0,
        };

        assert!(st.update_if_changed(w1, p1));
        assert!(!st.update_if_changed(w1, p1));
        assert!(st.update_if_changed(w1, p2));
        assert!(!st.update_if_changed(w1, p2));
        assert!(st.update_if_changed(w2, p2));
    }
}
