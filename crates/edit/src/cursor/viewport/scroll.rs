//! Line/filler stepping and screen coordinates share viewport/text owners.
use super::super::{
    buf_line_count, check_cursor, check_cursor_lnum, curbuf, cursor_pos, curwin, win_flags_and_not,
    win_flags_get, win_flags_or, win_read, win_redraw, win_write, with_buf_line,
    with_buf_line_cstr, with_cursor_mut,
};
use super::*;
pub(crate) use crate::value::abi_types::W_BOTFILL;
use reovim_display::decoration_lifecycle::lines_concealed;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow};
#[inline]
fn invalid_line_error_ptr() -> *const u8 {
    reovim_base::errors::E_INVALID_LINE_NUMBER_NR
        .as_ptr()
        .cast()
}
#[inline]
fn win_buf(win: LiveWindow<'_>) -> LiveBuffer<'_> {
    win.buffer().expect("window has live buffer")
}
#[inline]
fn win_buf_lines(win: LiveWindow<'_>) -> i32 {
    buf_line_count(win_buf(win))
}
#[inline]
fn validate_botline(win: LiveWindow<'_>) {
    if win_flags_get(win) & 32 == 0 {
        botline(win);
    }
}
/// Safe Rust snapshot of the last `(window, position)` seen by `do_check_cursorbind`,
/// replacing `reovim_cursorbind_previous_window` and `reovim_cursorbind_previous_position`.
#[derive(Clone, Copy)]
struct CursorbindState {
    window: Option<WindowRef>,
    position: Position,
}

impl CursorbindState {
    const fn empty() -> Self {
        Self {
            window: None,
            position: Position {
                line: 0,
                col: 0,
                extra: 0,
            },
        }
    }

    fn update_if_changed(&mut self, window: Option<WindowRef>, pos: Position) -> bool {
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
fn backwards(win: LiveWindow<'_>, lp: &mut LineOffset, limit: bool) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; fold/decor/plines helpers are live on the editor thread.
    unsafe {
        if lp.filler < plines::fill(win, lp.line) {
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
            plines::nofill(win, lp.line, limit)
        };
    }
}
fn forwards(win: LiveWindow<'_>, lp: &mut LineOffset) {
    let w = win.as_ptr();
    let line_count = win_buf_lines(win);
    // SAFETY: `win` is a live `WindowRef`; fold/decor/plines helpers are live on the editor thread.
    unsafe {
        if lp.filler < plines::fill(win, lp.line + 1) {
            lp.filler += 1;
            lp.height = 1;
            return;
        }
        lp.line += 1;
        lp.filler = 0;
        lp.height = if lp.line > line_count {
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
            plines::nofill(win, lp.line, true)
        };
    }
}
fn top_offset(win: LiveWindow<'_>) -> bool {
    let w = win.as_ptr();
    let top = win_read(win, win::TOPLINE);
    let cur_line = cursor_pos(win).line;
    // SAFETY: `win` is a live `WindowRef`; scrolloff and decor state are live on the editor thread.
    let (so, needs_scan) = unsafe {
        let so = crate::options::reovim_get_scrolloff_value(w);
        let needs_scan = i64::from(cur_line) < i64::from(top) + so || lines_concealed(win);
        (so, needs_scan)
    };
    if needs_scan {
        let mut lo = LineOffset {
            line: cur_line,
            filler: 0,
            height: 0,
        };
        let mut n = win_read(win, win::TOPFILL);
        while i64::from(n) < so {
            backwards(win, &mut lo, true);
            let cur_top = win_read(win, win::TOPLINE);
            if lo.line < cur_top || (lo.line == cur_top && lo.filler > 0) {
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
/// Inputs for clamping a cursor virtual column under smoothscroll when on `topline`.
#[derive(Clone, Copy)]
struct SmsTargetInputs {
    col: i32,
    so: i64,
    width1: i32,
    width2: i32,
    view_height: i32,
    topline: i32,
    skip: i32,
    overlap: i32,
    line_size: i32,
}

/// How often `width2`, the cells of a continuation row, is taken from `size` until no more than one
/// row is left. A row of less than no cells makes the rest larger, until it wraps around as in nvim.
/// With exactly none there is no end to it, so nothing is taken.
fn sms_full_rows(size: i32, width2: i32) -> i32 {
    if size <= width2 || width2 == 0 {
        0
    } else if width2 > 0 {
        (size - 1) / width2
    } else {
        ((i64::from(i32::MAX) - i64::from(size)) / -i64::from(width2) + 1) as i32
    }
}

/// Computes the clamped virtual column for smoothscroll when the cursor line is at `topline`.
fn compute_sms_target_col(input: SmsTargetInputs) -> i32 {
    let mut so_cols = if input.so == 0 {
        0
    } else {
        i64::from(input.width1) + (input.so - 1) * i64::from(input.width2)
    };
    let space = (input.view_height - 1) * input.width2;
    if input.topline == 1 && input.skip == 0 {
        so_cols = 0;
    } else if so_cols > i64::from(space / 2) {
        so_cols = i64::from(space / 2);
    }
    while so_cols > i64::from(input.line_size)
        && so_cols - i64::from(input.width2) >= i64::from(input.width1)
        && input.width1 > 0
    {
        so_cols -= i64::from(input.width2);
    }
    if so_cols >= i64::from(input.width1) && so_cols > i64::from(input.line_size) {
        so_cols -= i64::from(input.width1);
    }
    let top = i64::from(input.skip)
        + if so_cols != 0 {
            so_cols
        } else {
            i64::from(input.overlap)
        };
    let bot =
        i64::from(input.skip + input.width1 + (input.view_height - 1) * input.width2) - so_cols;
    let mut col = input.col;
    if i64::from(col) < top {
        if col < input.width1 {
            col = col.wrapping_add(input.width1);
        }
        while input.width2 > 0 && i64::from(col) < top {
            col += input.width2;
        }
    } else {
        while input.width2 > 0 && i64::from(col) >= bot {
            col -= input.width2;
        }
    }
    col
}
fn correct_sms(win: LiveWindow<'_>) {
    if win_read(win, win::SMOOTHSCROLL) == 0
        || win_read(win, win::WRAP) == 0
        || cursor_pos(win).line != win_read(win, win::TOPLINE)
    {
        return;
    }
    // SAFETY: `win` is a live `WindowRef`; scrolloff state is live on the editor thread.
    let so = unsafe { crate::options::reovim_get_scrolloff_value(win.as_ptr()) };
    let view_width = win_read(win, win::VIEW_WIDTH);
    let view_height = win_read(win, win::VIEW_HEIGHT);
    let topline = win_read(win, win::TOPLINE);
    let skip = win_read(win, win::SKIPCOL);
    let width1 = view_width - col_off(win);
    let width2 = width1 + col_off2(win);
    let line_size = if so == 0 {
        0
    } else {
        plines::linetabsize_eol(win, topline)
    };
    let overlap = if skip == 0 {
        0
    } else {
        marker(win, view_width - width2)
    };
    validate_vcol(win);
    let old_vcol = win_read(win, win::VIRTUAL_COLUMN);
    let col = compute_sms_target_col(SmsTargetInputs {
        col: old_vcol,
        so,
        width1,
        width2,
        view_height,
        topline,
        skip,
        overlap,
        line_size,
    });
    if col != old_vcol {
        win_write(win, win::CURSWANT, col);
        let rc = crate::cursor::reovim_coladvance(win, col);
        win_flags_and_not(
            win,
            crate::cursor::VALID_WROW
                | crate::cursor::VALID_WCOL
                | crate::cursor::VALID_CHEIGHT
                | crate::cursor::VALID_CROW
                | crate::cursor::VALID_VIRTCOL,
        );
        if rc == 0 && win_read(win, win::SKIPCOL) > 0 && cursor_pos(win).line < win_buf_lines(win) {
            validate_vcol(win);
            if win_read(win, win::VIRTUAL_COLUMN) < win_read(win, win::SKIPCOL) + overlap {
                with_cursor_mut(win, |pos| {
                    pos.line += 1;
                    pos.col = 0;
                    pos.extra = 0;
                });
                win_write(win, win::CURSWANT, 0);
                win_flags_and_not(win, crate::cursor::VALID_VIRTCOL);
            }
        }
    }
}
fn screen_position(win: LiveWindow<'_>, pos: &Position, local: bool) -> ScreenPos {
    let w = win.as_ptr();
    let (mut scol, mut ccol, mut ecol, mut row, mut off) = (0, 0, 0, 0, 0);
    let mut visible = false;
    let mut folded = false;
    let mut n = pos.line;
    let topline = win_read(win, win::TOPLINE);
    if n >= topline && n <= win_read(win, win::BOTLINE) {
        // SAFETY: `win` is a live `WindowRef`; fold and plines state are live on the editor thread.
        unsafe {
            folded = crate::value::window::eval_retired::reovim_window_folding(
                w,
                n,
                &mut n,
                ptr::null_mut(),
            );
            row = plines::plines_range(win, topline, n - 1, i32::MAX);
            row -= adjust_plines(win);
            row += if n == topline {
                win_read(win, win::TOPFILL)
            } else {
                plines::fill(win, n)
            };
        }
        visible = true;
    } else if local && n >= topline {
        row = win_read(win, win::VIEW_HEIGHT) - 1;
    }
    if (local || visible) && n > 0 && n <= win_buf_lines(win) {
        let coloff = col_off(win);
        let rowbase = if local {
            0
        } else {
            win_read(win, win::ROW) + win_read(win, win::ROW_OFFSET)
        };
        let colbase = if local {
            0
        } else {
            win_read(win, win::COL) + win_read(win, win::COL_OFFSET)
        };
        if folded {
            row += rowbase + 1;
            off = colbase + 1 + coloff;
        } else {
            let mut pos_copy = *pos;
            plines::vcol(
                win,
                &mut pos_copy,
                Some(&mut scol),
                Some(&mut ccol),
                Some(&mut ecol),
            );
            let mut col = scol.wrapping_add(coloff);
            let view_width = win_read(win, win::VIEW_WIDTH);
            let width = view_width - coloff + col_off2(win);
            if win_read(win, win::WRAP) != 0 && col >= view_width && width > 0 {
                let ro = if visible {
                    (col - view_width) / width + 1
                } else {
                    0
                };
                col -= ro * width;
                row += ro;
            }
            col = col.wrapping_sub(win_read(win, win::LEFTCOL));
            if col >= 0 && col < view_width && row >= 0 && row < win_read(win, win::VIEW_HEIGHT) {
                off = col.wrapping_sub(scol).wrapping_add(colbase + 1);
                row += rowbase + 1;
            } else {
                scol = 0;
                ccol = 0;
                ecol = 0;
                if local {
                    off = if col < 0 { -1 } else { view_width + 1 };
                } else {
                    row = 0;
                }
            }
        }
    }
    ScreenPos {
        row,
        scol: scol.wrapping_add(off),
        ccol: ccol.wrapping_add(off),
        ecol: ecol.wrapping_add(off),
    }
}
/// Converts a 0-based byte offset in `line_cstr` (NUL-terminated) to a 1-based byte column,
/// backing up to the previous UTF-8 character head when `offset` sits on the trailing NUL.
fn virtual_col_byte_index(line_cstr: &[u8], offset: i32) -> i32 {
    let Ok(idx) = usize::try_from(offset) else {
        return 0;
    };
    let mut idx = idx.min(line_cstr.len().saturating_sub(1));
    if line_cstr.get(idx).copied().unwrap_or(0) == 0 {
        if idx == 0 {
            return 0;
        }
        idx -= crate::value::mbyte::utf_head_off_slice(line_cstr, idx - 1) + 1;
    }
    idx as i32 + 1
}
fn virtual_column(win: LiveWindow<'_>, n: i32, col: i32) -> i32 {
    // SAFETY: `win` is a live `WindowRef`; buffer line `n` is valid on the editor thread.
    let offset = crate::cursor::mouse::vcol2col(win, n, col - 1, None);
    with_buf_line_cstr(win_buf(win), n, |line_cstr| {
        virtual_col_byte_index(line_cstr, offset)
    })
}
scroll!(reovim_textpos2screenpos,(w:*mut c_void,p:*mut Position,row:*mut i32,start:*mut i32,col:*mut i32,end:*mut i32,local:bool)->(),s,{
    let sp = screen_position(WindowRef::from_raw_unchecked(w).as_live(), &*p, local);
    *row = sp.row;
    *start = sp.scol;
    *col = sp.ccol;
    *end = sp.ecol;
});
scroll!(reovim_f_virtcol2col,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
    (*ret).set_number(-1);
    for i in 0..3{if !crate::value::arg_check::ArgType::Number.check(&*args.add(i),i){return;}}
    let Some(win)=LiveWindow::from_raw(crate::value::window::reovim_find_win_by_nr_or_id(args)) else {return;};
    let mut error=false;let n=crate::value::reovim_tv_get_number_chk(args.add(1),&mut error)as i32;if error||n<0||n>win_buf_lines(win){return;}
    let col=crate::value::reovim_tv_get_number_chk(args.add(2),&mut error)as i32;if error||col<0{return;}(*ret).set_number(i64::from(virtual_column(win,n,col)));
});
scroll!(reovim_f_screenpos,(args:*mut crate::value::Value,ret:*mut crate::value::Value,_data:*mut c_void)->(),s,{
    crate::value::reovim_tv_dict_alloc_ret(ret);let dict=(*ret).dict_ptr();
    let Some(win)=LiveWindow::from_raw(crate::value::window::reovim_find_win_by_nr_or_id(args)) else {return;};
    let number=|index: usize| crate::value::ValueRef::from_value(&*args.add(index)).number_or_zero();
    let line=number(1);let mut p=Position{line:line as i32,col:(number(2) as i32).saturating_sub(1),extra:0};
    if p.line>win_buf_lines(win){(crate::value::typval_retired::reovim_value_number_error)(invalid_line_error_ptr(),line);return;}p.col=p.col.max(0);
    let sp=screen_position(win,&p,false);
    for (key,n)in[(c"row",sp.row),(c"col",sp.scol),(c"curscol",sp.ccol),(c"endcol",sp.ecol)]{crate::value::reovim_tv_dict_add_nr(dict,key.as_ptr().cast(),key.to_bytes().len(),i64::from(n));}
});
#[inline(never)]
pub(crate) fn advance(w: LiveWindow<'_>, col: i32) -> i32 {
    crate::cursor::reovim_coladvance(w, col)
}
fn correct(win: LiveWindow<'_>) {
    let w = win.as_ptr();
    let line_count = win_buf_lines(win);
    let view_height = win_read(win, win::VIEW_HEIGHT);
    // SAFETY: `win` is a live `WindowRef`; scrolloff, mouse, and viewport state are live.
    let (top, bot, cln) = unsafe {
        let (mut above_wanted, mut below_wanted) = (
            crate::options::reovim_get_scrolloff_value(w),
            crate::options::reovim_get_scrolloff_value(w),
        );
        if reovim_base::editor_globals::mouse_dragging() > 0 {
            above_wanted = i64::from(reovim_base::editor_globals::mouse_dragging() - 1);
            below_wanted = above_wanted;
        }
        if win_read(win, win::TOPLINE) == 1 {
            above_wanted = 0;
            below_wanted = below_wanted.min(i64::from(view_height / 2));
        }
        validate_botline(win);
        if win_read(win, win::BOTLINE) == line_count + 1
            && reovim_base::editor_globals::mouse_dragging() == 0
        {
            below_wanted = 0;
            above_wanted = above_wanted.min(i64::from((view_height - 1) / 2));
        }
        let cln = cursor_pos(win).line;
        if i64::from(cln) >= i64::from(win_read(win, win::TOPLINE)) + above_wanted
            && i64::from(cln) < i64::from(win_read(win, win::BOTLINE)) - below_wanted
            && !lines_concealed(win)
        {
            return;
        }
        if win_read(win, win::SMOOTHSCROLL) != 0
            && win_read(win, win::WRAP) == 0
            && win_read(win, win::CLINE_HEIGHT) == view_height
        {
            reset_skip(win);
            return;
        }
        let (mut top, mut bot) = (win_read(win, win::TOPLINE), win_read(win, win::BOTLINE) - 1);
        let (mut above, mut below) = (win_read(win, win::TOPFILL), win_read(win, win::FILLER_ROWS));
        while (i64::from(above) < above_wanted || i64::from(below) < below_wanted) && top < bot {
            if i64::from(below) < below_wanted
                && (below <= above || i64::from(above) >= above_wanted)
            {
                below += plines::full(win, bot, None, None, true, true);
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
                above += plines::nofill(win, top, true);
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    top,
                    ptr::null_mut(),
                    &mut top,
                );
                if top < bot {
                    above += plines::fill(win, top + 1);
                }
                top += 1;
            }
        }
        (top, bot, cln)
    };
    if top == bot || bot == 0 {
        with_cursor_mut(win, |pos| pos.line = top);
    } else if top > bot {
        with_cursor_mut(win, |pos| pos.line = bot);
    } else {
        if cln < top && win_read(win, win::TOPLINE) > 1 {
            with_cursor_mut(win, |pos| pos.line = top);
            win_flags_and_not(
                win,
                crate::cursor::VALID_WROW
                    | crate::cursor::VALID_WCOL
                    | crate::cursor::VALID_CHEIGHT
                    | crate::cursor::VALID_CROW,
            );
        }
        if cln > bot && win_read(win, win::BOTLINE) <= line_count {
            with_cursor_mut(win, |pos| pos.line = bot);
            win_flags_and_not(
                win,
                crate::cursor::VALID_WROW
                    | crate::cursor::VALID_WCOL
                    | crate::cursor::VALID_CHEIGHT
                    | crate::cursor::VALID_CROW,
            );
        }
    }
    check_moved(win);
    win_flags_or(win, crate::cursor::VALID_TOPLINE);
    win_write(win, win::VIEWPORT_INVALID, true);
}
fn down(win: LiveWindow<'_>, count: i32, byfold: bool) -> bool {
    let w = win.as_ptr();
    let mut done = 0;
    let (mut width1, mut width2) = (0, 0);
    let sms = win_read(win, win::WRAP) != 0 && win_read(win, win::SMOOTHSCROLL) != 0;
    if sms {
        width1 = win_read(win, win::VIEW_WIDTH) - col_off(win);
        width2 = width1 + col_off2(win);
    }
    let mut moved = false;
    // SAFETY: `win` is a live `WindowRef`; buffer, fold, and decor state are live on the editor thread.
    unsafe {
        let mut folded_top = win_read(win, win::TOPLINE);
        if crate::value::window::eval_retired::reovim_window_folding(
            w,
            folded_top,
            &mut folded_top,
            ptr::null_mut(),
        ) {
            win_write(win, win::TOPLINE, folded_top);
        }
        validate_cursor_win(win);
        let mut todo = count;
        while todo > 0 {
            let top = win_read(win, win::TOPLINE);
            let fill = win_read(win, win::TOPFILL);
            let can_fill =
                fill < win_read(win, win::VIEW_HEIGHT) - 1 && fill < plines::fill(win, top);
            if top == 1 && !can_fill && (!sms || win_read(win, win::SKIPCOL) < width1) {
                break;
            }
            let skip = win_read(win, win::SKIPCOL);
            if sms && skip >= width1 {
                let amount = if skip >= width1 + width2 {
                    width2
                } else {
                    width1
                };
                win_write(win, win::SKIPCOL, skip - amount);
                win_redraw(win, 40);
                done += 1;
            } else if can_fill {
                win_write(win, win::TOPFILL, fill + 1);
                done += 1;
            } else {
                let next_top = top - 1;
                win_write(win, win::TOPLINE, next_top);
                win_write(win, win::SKIPCOL, 0);
                win_write(win, win::TOPFILL, 0);
                let mut first = 0;
                if crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    next_top,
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
                        todo -= next_top - first - 1;
                    }
                    win_write(
                        win,
                        win::BOTLINE,
                        win_read(win, win::BOTLINE) - (next_top - first),
                    );
                    win_write(win, win::TOPLINE, first);
                } else if crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    next_top - 1,
                    false,
                ) {
                    todo += 1;
                } else if sms {
                    let mut size = plines::linetabsize_eol(win, next_top);
                    if size > width1 {
                        win_write(win, win::SKIPCOL, width1);
                        size = size.wrapping_sub(width1);
                        win_redraw(win, 40);
                    }
                    let rows = sms_full_rows(size, width2);
                    let skip = win_read(win, win::SKIPCOL);
                    win_write(
                        win,
                        win::SKIPCOL,
                        skip.wrapping_add(width2.wrapping_mul(rows)),
                    );
                    done += 1;
                } else {
                    done += plines::nofill(win, next_top, true);
                }
            }
            win_write(win, win::BOTLINE, win_read(win, win::BOTLINE) - 1);
            win_flags_and_not(
                win,
                crate::cursor::VALID_BOTLINE | crate::cursor::VALID_BOTLINE_AP,
            );
            todo -= 1;
        }
        while win_read(win, win::TOPLINE) > 1
            && crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                w,
                win_read(win, win::TOPLINE) - 2,
                false,
            )
        {
            let mut next_top = win_read(win, win::TOPLINE) - 1;
            win_write(win, win::TOPLINE, next_top);
            if crate::value::window::eval_retired::reovim_window_folding(
                w,
                next_top,
                &mut next_top,
                ptr::null_mut(),
            ) {
                win_write(win, win::TOPLINE, next_top);
            }
        }
        win_write(win, win::WROW, win_read(win, win::WROW) + done);
        win_write(win, win::CLINE_ROW, win_read(win, win::CLINE_ROW) + done);
        if cursor_pos(win).line == win_read(win, win::TOPLINE) {
            win_write(win, win::CLINE_ROW, 0);
        }
        reovim_check_topfill(w, true);
        let mut row = win_read(win, win::WROW);
        let view_width = win_read(win, win::VIEW_WIDTH);
        if win_read(win, win::WRAP) != 0 && view_width != 0 {
            validate_vcol(win);
            validate_height(win);
            row += win_read(win, win::CLINE_HEIGHT)
                - 1
                - win_read(win, win::VIRTUAL_COLUMN) / view_width;
        }
        let view_height = win_read(win, win::VIEW_HEIGHT);
        while row >= view_height && cursor_pos(win).line > 1 {
            let mut first = 0;
            let n = cursor_pos(win).line;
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
                with_cursor_mut(win, |pos| pos.line = (first - 1).max(1));
            } else {
                // The cursor leaves the line first: 'concealcursor' keeps its line visible, so a
                // concealed line has no rows only once the cursor is off it.
                with_cursor_mut(win, |pos| pos.line -= 1);
                row -= plines::plines_win(win, n, true);
            }
            win_flags_and_not(
                win,
                crate::cursor::VALID_WROW
                    | crate::cursor::VALID_WCOL
                    | crate::cursor::VALID_CHEIGHT
                    | crate::cursor::VALID_CROW
                    | crate::cursor::VALID_VIRTCOL,
            );
            moved = true;
        }
    }
    if moved {
        super::retired::foldAdjustCursor(w);
        advance(win, win_read(win, win::CURSWANT));
    }
    let topline = win_read(win, win::TOPLINE);
    with_cursor_mut(win, |pos| pos.line = pos.line.max(topline));
    moved
}
fn up(win: LiveWindow<'_>, count: i32, byfold: bool) -> bool {
    let w = win.as_ptr();
    let old_top = win_read(win, win::TOPLINE);
    let old_bot = win_read(win, win::BOTLINE);
    let sms = win_read(win, win::WRAP) != 0 && win_read(win, win::SMOOTHSCROLL) != 0;
    let length = win_buf_lines(win);
    // SAFETY: `win` is a live `WindowRef`; buffer, fold, and decor state are live on the editor thread.
    unsafe {
        if sms || (byfold && lines_concealed(win)) || plines::may_fill(win) {
            let width1 = win_read(win, win::VIEW_WIDTH) - col_off(win);
            let width2 = width1 + col_off2(win);
            let previous = win_read(win, win::SKIPCOL);
            let mut size = if sms {
                plines::linetabsize_eol(win, win_read(win, win::TOPLINE))
            } else {
                0
            };
            let mut todo = count;
            while todo > 0 {
                todo += i32::from(
                    crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        w,
                        win_read(win, win::TOPLINE) - 1,
                        false,
                    ),
                );
                let topfill = win_read(win, win::TOPFILL);
                if topfill > 0 {
                    win_write(win, win::TOPFILL, topfill - 1);
                } else {
                    let cur_top = win_read(win, win::TOPLINE);
                    let mut n = cur_top;
                    if byfold {
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            n,
                            ptr::null_mut(),
                            &mut n,
                        );
                    }
                    if n == cur_top && sms {
                        let skip = win_read(win, win::SKIPCOL);
                        let add = if skip > 0 { width2 } else { width1 };
                        win_write(win, win::SKIPCOL, skip + add);
                        if win_read(win, win::SKIPCOL) >= size {
                            if n == length {
                                win_write(win, win::SKIPCOL, skip);
                                break;
                            }
                            n += 1;
                        }
                    } else {
                        if n >= length {
                            break;
                        }
                        n += 1;
                    }
                    if n > cur_top {
                        win_write(
                            win,
                            win::BOTLINE,
                            win_read(win, win::BOTLINE) + (n - cur_top),
                        );
                        win_write(win, win::TOPLINE, n);
                        win_write(win, win::TOPFILL, plines::fill(win, n));
                        win_write(win, win::SKIPCOL, 0);
                        if todo > 1 && sms {
                            size = plines::linetabsize_eol(win, n);
                        }
                    }
                }
                todo -= 1;
            }
            if previous > 0 || win_read(win, win::SKIPCOL) > 0 {
                win_redraw(win, 40);
            }
        } else {
            win_write(win, win::TOPLINE, win_read(win, win::TOPLINE) + count);
            win_write(win, win::BOTLINE, win_read(win, win::BOTLINE) + count);
        }
        win_write(win, win::TOPLINE, win_read(win, win::TOPLINE).min(length));
        win_write(
            win,
            win::BOTLINE,
            win_read(win, win::BOTLINE).min(length + 1),
        );
        reovim_check_topfill(w, false);
        let mut top = win_read(win, win::TOPLINE);
        if crate::value::window::eval_retired::reovim_window_folding(
            w,
            top,
            &mut top,
            ptr::null_mut(),
        ) {
            win_write(win, win::TOPLINE, top);
        }
    }
    win_flags_and_not(
        win,
        crate::cursor::VALID_WROW | crate::cursor::VALID_CROW | crate::cursor::VALID_BOTLINE,
    );
    let top = win_read(win, win::TOPLINE);
    if cursor_pos(win).line < top {
        with_cursor_mut(win, |pos| pos.line = top);
        win_flags_and_not(
            win,
            crate::cursor::VALID_WROW
                | crate::cursor::VALID_WCOL
                | crate::cursor::VALID_CHEIGHT
                | crate::cursor::VALID_CROW
                | crate::cursor::VALID_VIRTCOL,
        );
        advance(win, win_read(win, win::CURSWANT));
    }
    old_top != win_read(win, win::TOPLINE) || old_bot != win_read(win, win::BOTLINE)
}
scroll!(reovim_cursor_correct,(w:*mut c_void)->(),s,{correct(WindowRef::from_raw_unchecked(w).as_live())});
scroll!(reovim_scrolldown,(w:*mut c_void,count:i32,byfold:i32)->bool,s,{down(WindowRef::from_raw_unchecked(w).as_live(),count,byfold!=0)});
scroll!(reovim_scrollup,(w:*mut c_void,count:i32,byfold:bool)->bool,s,{up(WindowRef::from_raw_unchecked(w).as_live(),count,byfold)});
fn down_clamp() {
    let cur = curwin();
    let w = cur.as_ptr();
    let top = win_read(cur, win::TOPLINE);
    // SAFETY: Single-threaded editor runtime; `cur` is live.
    unsafe {
        let fill = win_read(cur, win::TOPFILL) < plines::fill(cur, top);
        if top <= 1 && !fill {
            return;
        }
        validate_cursor_win(cur);
        let mut row = win_read(cur, win::WROW);
        row += if fill {
            1
        } else {
            plines::nofill(cur, top - 1, true)
        };
        let view_width = win_read(cur, win::VIEW_WIDTH);
        if win_read(cur, win::WRAP) != 0 && view_width != 0 {
            validate_height(cur);
            validate_vcol(cur);
            row += win_read(cur, win::CLINE_HEIGHT)
                - 1
                - win_read(cur, win::VIRTUAL_COLUMN) / view_width;
        }
        if i64::from(row)
            < i64::from(win_read(cur, win::VIEW_HEIGHT))
                - crate::options::reovim_get_scrolloff_value(w)
        {
            if fill {
                win_write(cur, win::TOPFILL, win_read(cur, win::TOPFILL) + 1);
                reovim_check_topfill(w, true);
            } else {
                win_write(cur, win::TOPLINE, top - 1);
                win_write(cur, win::TOPFILL, 0);
            }
            let mut new_top = win_read(cur, win::TOPLINE);
            if crate::value::window::eval_retired::reovim_window_folding(
                w,
                new_top,
                &mut new_top,
                ptr::null_mut(),
            ) {
                win_write(cur, win::TOPLINE, new_top);
            }
            win_write(cur, win::BOTLINE, win_read(cur, win::BOTLINE) - 1);
            win_flags_and_not(
                cur,
                crate::cursor::VALID_WROW
                    | crate::cursor::VALID_CROW
                    | crate::cursor::VALID_BOTLINE,
            );
        }
    }
}
fn up_clamp() {
    let cur = curwin();
    let w = cur.as_ptr();
    let top = win_read(cur, win::TOPLINE);
    let topfill = win_read(cur, win::TOPFILL);
    if top == buf_line_count(curbuf()) && topfill == 0 {
        return;
    }
    validate_cursor_win(cur);
    // SAFETY: Single-threaded editor runtime; `cur` is live.
    unsafe {
        let mut row = win_read(cur, win::WROW) - plines::nofill(cur, top, true) - topfill;
        let view_width = win_read(cur, win::VIEW_WIDTH);
        if win_read(cur, win::WRAP) != 0 && view_width != 0 {
            validate_vcol(cur);
            row -= win_read(cur, win::VIRTUAL_COLUMN) / view_width;
        }
        if i64::from(row) >= crate::options::reovim_get_scrolloff_value(w) {
            if topfill > 0 {
                win_write(cur, win::TOPFILL, topfill - 1);
            } else {
                let mut next_top = top;
                crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    next_top,
                    ptr::null_mut(),
                    &mut next_top,
                );
                win_write(cur, win::TOPLINE, next_top + 1);
            }
            win_write(cur, win::BOTLINE, win_read(cur, win::BOTLINE) + 1);
            win_flags_and_not(
                cur,
                crate::cursor::VALID_WROW
                    | crate::cursor::VALID_CROW
                    | crate::cursor::VALID_BOTLINE,
            );
        }
    }
}
fn cursor_bind() {
    let old_window = curwin();
    let p = cursor_pos(old_window);
    if !CURSORBIND_STATE.with_borrow_mut(|st| st.update_if_changed(Some(old_window.raw()), p)) {
        return;
    }
    let want = win_read(old_window, win::CURSWANT);
    let set_want = win_read(old_window, win::SET_CURSWANT);
    let old_buffer = curbuf();
    // SAFETY: Single-threaded editor runtime; window list, `curwin`, and visual globals are live.
    unsafe {
        let old_select = reovim_base::editor_globals::visual_select();
        let old_active = reovim_base::editor_globals::visual_active();
        reovim_base::editor_globals::set_visual_select(false);
        reovim_base::editor_globals::set_visual_active(false);
        let mut w_opt = crate::value::window::host::firstwin_live();
        while let Some(win) = w_opt {
            *crate::value::window::host::current_win() = win.as_ptr();
            *crate::value::window::host::current_buf() = win_buf(win).as_ptr();
            if win.raw() != old_window.raw() && win_read(win, win::CURSORBIND) != 0 {
                let target_line = if win_read(win, win::DIFF) != 0 {
                    super::retired::diff_get_corresponding_line(old_buffer.as_ptr(), p.line)
                } else {
                    p.line
                };
                with_cursor_mut(win, |pos| {
                    pos.line = target_line;
                    pos.col = p.col;
                    pos.extra = p.extra;
                });
                win_write(win, win::CURSWANT, want);
                win_write(win, win::SET_CURSWANT, set_want);
                let restart = reovim_base::editor_globals::restart_edit();
                reovim_base::editor_globals::set_restart_edit(1);
                check_cursor(win);
                if win_read(win, win::SCROLLBIND) == 0 {
                    validate_cursor_win(win);
                }
                reovim_base::editor_globals::set_restart_edit(restart);
                with_cursor_mut(win, |pos| {
                    crate::value::marks::adjust_mb_pos(win_buf(win), pos);
                });
                win_redraw(win, 10);
                if win_read(win, win::SCROLLBIND) == 0 {
                    update_top(win);
                }
                win_write(win, win::REDR_STATUS, true);
            }
            w_opt = win.next();
        }
        reovim_base::editor_globals::set_visual_select(old_select);
        reovim_base::editor_globals::set_visual_active(old_active);
        *crate::value::window::host::current_win() = old_window.as_ptr();
        *crate::value::window::host::current_buf() = old_buffer.as_ptr();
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
    let cur = curwin();
    let top = win_read(cur, win::TOPLINE);
    let skip = win_read(cur, win::SKIPCOL);
    let fill = win_read(cur, win::TOPFILL);
    let line = cursor_pos(cur).line;
    let moved = if forward {
        up(cur, count, true)
    } else {
        down(cur, count, true)
    };
    // SAFETY: `cur` is a live `WindowRef`; scrolloff state is live on the editor thread.
    let so = unsafe { crate::options::reovim_get_scrolloff_value(cur.as_ptr()) };
    if so > 0 {
        correct(cur);
        check_moved(cur);
        win_flags_or(cur, crate::cursor::VALID_TOPLINE);
        while win_read(cur, win::TOPLINE) == top
            && win_read(cur, win::SKIPCOL) == skip
            && win_read(cur, win::TOPFILL) == fill
        {
            if forward {
                if cursor_pos(cur).line > line
                    || !crate::input::edit::motion::reovim_cursor_down(1, false)
                {
                    break;
                }
            } else if cursor_pos(cur).line < line
                || top == 1
                || !crate::input::edit::motion::reovim_cursor_up(1, false)
            {
                break;
            }
            check_moved(cur);
            win_flags_or(cur, crate::cursor::VALID_TOPLINE);
        }
    }
    if moved {
        win_write(cur, win::VIEWPORT_INVALID, true);
    }
    correct_sms(cur);
    if cursor_pos(cur).line != line {
        advance(cur, win_read(cur, win::CURSWANT));
    }
    win_redraw(cur, 10);
}
fn overlap(dir: i32) -> i32 {
    let cur = curwin();
    let minimum = win_read(cur, win::VIEW_HEIGHT) - 2;
    validate_botline(cur);
    let topline = win_read(cur, win::TOPLINE);
    let botline_val = win_read(cur, win::BOTLINE);
    if (dir == -1 && topline == 1) || (dir == 1 && botline_val > buf_line_count(curbuf())) {
        return minimum + 2;
    }
    let mut lo = LineOffset {
        line: if dir == 1 { botline_val } else { topline - 1 },
        filler: 0,
        height: 0,
    };
    {
        lo.filler = plines::fill(cur, lo.line + i32::from(dir == -1))
            - if dir == 1 {
                win_read(cur, win::FILLER_ROWS)
            } else {
                win_read(cur, win::TOPFILL)
            };
        lo.height = if lo.filler > 0 {
            1
        } else {
            plines::nofill(cur, lo.line, true)
        };
    }
    let step = |lo: &mut LineOffset| {
        if dir == 1 {
            backwards(cur, lo, true);
        } else {
            forwards(cur, lo);
        }
    };
    let h1 = lo.height;
    if h1 > minimum {
        return minimum + 2;
    }
    step(&mut lo);
    let h2 = lo.height;
    if h2 == i32::MAX || h2 + h1 > minimum {
        return minimum + 2;
    }
    step(&mut lo);
    let h3 = lo.height;
    if h3 == i32::MAX || h3 + h2 > minimum {
        return minimum + 2;
    }
    step(&mut lo);
    let h4 = lo.height;
    if h4 == i32::MAX || h4 + h3 + h2 > minimum || h3 + h2 + h1 > minimum {
        minimum + 1
    } else {
        minimum
    }
}
/// Computes `(fixdir, count)` when temporary smoothscroll leaves a positive `skipcol`.
fn smooth_scroll_fix_count(
    dir: i32,
    old_top: i32,
    new_top: i32,
    skip: i32,
    width1: i32,
    width2: i32,
    line_cells: impl FnOnce() -> i32,
) -> (i32, i32) {
    let fixdir = if i64::from(new_top - old_top).abs() > i64::from(dir == -1) {
        -dir
    } else {
        dir
    };
    let count = if fixdir == 1 {
        1 + (line_cells() - skip - width1 + width2 - 1) / width2
    } else {
        1 + (skip - width1 - 1) / width2
    };
    (fixdir, count)
}
fn smooth(dir: i32, mut count: i32, curscount: &mut i32) -> bool {
    let cur = curwin();
    let sms = win_read(cur, win::SMOOTHSCROLL);
    let skip = win_read(cur, win::SKIPCOL);
    let top = win_read(cur, win::TOPLINE);
    let fill = win_read(cur, win::TOPFILL);
    win_write(cur, win::SMOOTHSCROLL, 1);
    scroll_redraw(dir == 1, count);
    let cur_skip = win_read(cur, win::SKIPCOL);
    if sms == 0 && cur_skip > 0 {
        let cur_top = win_read(cur, win::TOPLINE);
        let width1 = win_read(cur, win::VIEW_WIDTH) - col_off(cur);
        let width2 = width1 + col_off2(cur);
        let (fixdir, fix_count) =
            smooth_scroll_fix_count(dir, top, cur_top, cur_skip, width1, width2, || {
                plines::linetabsize_eol(cur, cur_top)
            });
        count = fix_count;
        scroll_redraw(fixdir == 1, count);
        *curscount += count * if fixdir == dir { 1 } else { -1 };
    }
    win_write(cur, win::SMOOTHSCROLL, sms);
    win_read(cur, win::TOPLINE) != top
        || win_read(cur, win::TOPFILL) != fill
        || win_read(cur, win::SKIPCOL) != skip
}
pub fn reovim_scroll_redraw(direction: i32, count: i32) {
    scroll_redraw(direction != 0, count);
}
fn halfway(win: LiveWindow<'_>, atend: bool, prefer_above: bool) {
    let w = win.as_ptr();
    let old_top = win_read(win, win::TOPLINE);
    let view_height = win_read(win, win::VIEW_HEIGHT);
    let line_count = win_buf_lines(win);
    let mut lo = LineOffset {
        line: cursor_pos(win).line,
        filler: 0,
        height: 0,
    };
    let mut bo = LineOffset {
        line: lo.line,
        filler: 0,
        height: 0,
    };
    // SAFETY: `win` is a live `WindowRef`; viewport and fold state are live on the editor thread.
    unsafe {
        crate::value::window::eval_retired::reovim_window_folding(
            w,
            lo.line,
            &mut lo.line,
            &mut bo.line,
        );
        let mut used = plines::nofill(win, lo.line, true);
        let mut top = lo.line;
        let mut skip = 0;
        let sms = win_read(win, win::WRAP) != 0 && win_read(win, win::SMOOTHSCROLL) != 0;
        let mut want = 0;
        if sms {
            if atend {
                want = (view_height - used) / 2;
                used = 0;
            } else {
                want = view_height;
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
                if !atend && bo.line < line_count {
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
                    if bo.line < line_count {
                        forwards(win, &mut bo);
                        used += bo.height;
                        if used > view_height {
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
                    if used > view_height {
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
        let mut folded_top = win_read(win, win::TOPLINE);
        if crate::value::window::eval_retired::reovim_window_folding(
            w,
            top,
            &mut folded_top,
            ptr::null_mut(),
        ) {
            win_write(win, win::TOPLINE, folded_top);
        } else if win_read(win, win::TOPLINE) != top
            || skip != 0
            || win_read(win, win::SKIPCOL) != 0
        {
            win_write(win, win::TOPLINE, top);
            if skip != 0 {
                win_write(win, win::SKIPCOL, skip);
                win_redraw(win, 40);
            } else if sms {
                reset_skip(win);
            }
        }
        win_write(win, win::TOPFILL, fill);
        if old_top > win_read(win, win::TOPLINE) + view_height {
            win_write(win, win::BOTFILL, false);
        }
        reovim_check_topfill(w, false);
    }
    win_flags_and_not(
        win,
        crate::cursor::VALID_WROW
            | crate::cursor::VALID_CROW
            | crate::cursor::VALID_BOTLINE
            | crate::cursor::VALID_BOTLINE_AP,
    );
    win_flags_or(win, crate::cursor::VALID_TOPLINE);
}
fn cursor_top(win: LiveWindow<'_>, min_scroll: i32, always: bool) {
    let w = win.as_ptr();
    let old_top = win_read(win, win::TOPLINE);
    let old_skip = win_read(win, win::SKIPCOL);
    let old_fill = win_read(win, win::TOPFILL);
    let cur_line = cursor_pos(win).line;
    let view_height = win_read(win, win::VIEW_HEIGHT);
    let line_count = win_buf_lines(win);
    validate_height(win);
    // SAFETY: `win` is a live `WindowRef`; viewport, scrolloff, and buffer state are live.
    unsafe {
        let mut off = crate::options::reovim_get_scrolloff_value(w);
        if reovim_base::editor_globals::mouse_dragging() > 0 {
            off = i64::from(reovim_base::editor_globals::mouse_dragging() - 1);
        }
        let mut used = win_read(win, win::CLINE_HEIGHT);
        let mut scrolled = if cur_line < old_top { used } else { 0 };
        let (mut top, mut bot) = (0, 0);
        if crate::value::window::eval_retired::reovim_window_folding(
            w, cur_line, &mut top, &mut bot,
        ) {
            top -= 1;
            bot += 1;
        } else {
            top = cur_line - 1;
            bot = cur_line + 1;
        }
        let mut new_top = top + 1;
        let mut extra = plines::fill(win, cur_line);
        while top > 0 {
            let n = plines::nofill(win, top, true);
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                top,
                &mut top,
                ptr::null_mut(),
            );
            if top < old_top {
                scrolled += n;
            }
            if (new_top >= old_top || scrolled > min_scroll) && i64::from(extra) >= off {
                break;
            }
            used += n;
            if i64::from(extra + n) <= off && bot < line_count {
                used += plines::full(win, bot, Some(&mut bot), None, true, true);
            }
            if used > view_height {
                break;
            }
            extra += n;
            new_top = top;
            top -= 1;
            bot += 1;
        }
        if used > view_height {
            halfway(win, false, false);
        } else {
            if new_top < old_top || always {
                win_write(win, win::TOPLINE, new_top);
            }
            let clamped_top = win_read(win, win::TOPLINE).min(cur_line);
            win_write(win, win::TOPLINE, clamped_top);
            let mut fill = plines::fill(win, clamped_top);
            if fill > 0 && i64::from(extra) > off {
                fill = (fill - (extra - off as i32)).max(0);
            }
            win_write(win, win::TOPFILL, fill);
            reovim_check_topfill(w, false);
            if win_read(win, win::TOPLINE) != old_top {
                reset_skip(win);
            } else if win_read(win, win::TOPLINE) == cur_line {
                validate_vcol(win);
                if win_read(win, win::SKIPCOL) >= win_read(win, win::VIRTUAL_COLUMN) {
                    reset_skip(win);
                }
            }
            if win_read(win, win::TOPLINE) != old_top
                || win_read(win, win::SKIPCOL) != old_skip
                || win_read(win, win::TOPFILL) != old_fill
            {
                win_flags_and_not(
                    win,
                    crate::cursor::VALID_WROW
                        | crate::cursor::VALID_CROW
                        | crate::cursor::VALID_BOTLINE
                        | crate::cursor::VALID_BOTLINE_AP,
                );
            }
            win_flags_or(win, crate::cursor::VALID_TOPLINE);
            win_write(win, win::VIEWPORT_INVALID, true);
        }
    }
}
scroll!(reovim_scroll_cursor_top,(w:*mut c_void,min_scroll:i32,always:i32)->(),s,{cursor_top(WindowRef::from_raw_unchecked(w).as_live(),min_scroll,always!=0)});
scroll!(reovim_scroll_cursor_halfway,(w:*mut c_void,atend:bool,prefer_above:bool)->(),s,{halfway(WindowRef::from_raw_unchecked(w).as_live(),atend,prefer_above)});
fn page(
    dir: i32,
    mut count: i32,
    half: bool,
    command: &mut crate::cursor::mouse::control::Command,
) -> i32 {
    let cur = curwin();
    let w = cur.as_ptr();
    let mut moved = false;
    let length = buf_line_count(curbuf());
    let old_pos = cursor_pos(cur);
    let old_col = old_pos.col;
    let old_want = win_read(cur, win::CURSWANT);
    let old_line = old_pos.line;
    // SAFETY: Caller passes valid `oparg_T`/`cmdarg_T` scratch refs; `cur` is live.
    unsafe {
        if half {
            let view_height = win_read(cur, win::VIEW_HEIGHT);
            if count != 0 {
                win_write(cur, win::SCROLL, i64::from(view_height.min(count)));
            }
            count = view_height.min(win_read(cur, win::SCROLL) as i32);
            let mut curscount = count;
            let topline = win_read(cur, win::TOPLINE);
            if dir == 1 && (topline + view_height + count > length || lines_concealed(cur)) {
                let mut n = correct_topline(cur, topline, None, false, None);
                if n - count < view_height && topline < length {
                    n += plines::plines_range(cur, topline + 1, length, view_height + count);
                }
                if n < view_height + count {
                    count = n - view_height;
                }
            }
            if count > 0 {
                moved = smooth(dir, count, &mut curscount);
                with_cursor_mut(cur, |pos| {
                    pos.line = old_line;
                    pos.col = old_col;
                });
                win_write(cur, win::CURSWANT, old_want);
            }
            if win_read(cur, win::WRAP) != 0 {
                let _ = crate::value::normal_mode::screen_motion::reovim_nv_screengo(
                    &mut command.operator,
                    dir,
                    curscount,
                    true,
                );
            } else {
                let window = reovim_base::window_cursor::current();
                let from = window.cursor().line;
                reovim_base::window_cursor::set_cursor_line(if dir == 1 {
                    crate::input::edit::motion::line_below(window, from, curscount, true)
                } else {
                    crate::input::edit::motion::line_above(window, from, curscount, true)
                });
            }
        } else {
            let window = crate::value::window::host::window_option_val();
            let single_win = crate::value::window::host::firstwin_live()
                == crate::value::window::host::lastwin_live();
            let page = if single_win
                && window > 0
                && window < i64::from(crate::value::window::host::rows_val() - 1)
            {
                (window as i32 - 2).max(1)
            } else {
                overlap(dir)
            };
            count = count.wrapping_mul(page);
            moved = smooth(dir, count, &mut count);
            if moved {
                validate_botline(cur);
                let n = if dir == 1 {
                    win_read(cur, win::TOPLINE)
                } else {
                    win_read(cur, win::BOTLINE) - 1
                };
                with_cursor_mut(cur, |pos| pos.line = n.max(1));
            }
        }
        if crate::options::reovim_get_scrolloff_value(w) > 0 {
            correct(cur);
        }
        super::retired::foldAdjustCursor(w);
        let new_pos = cursor_pos(cur);
        moved = moved || old_col != new_pos.col || old_line != new_pos.line;
        if !moved {
            crate::input::reader::reovim_beep_flush();
        } else if win_read(cur, win::SMOOTHSCROLL) == 0 {
            crate::input::edit::motion::reovim_beginline(2 | 4);
        } else if crate::value::window::host::start_of_line_val() {
            crate::value::normal_mode::screen_motion::reovim_nv_g_home_m_cmd(command);
        }
    }
    i32::from(moved)
}
pub(crate) fn pagescroll(dir: i32, count: i32, half: bool) -> i32 {
    page(
        dir,
        count,
        half,
        &mut crate::cursor::mouse::control::Command::empty(),
    )
}
fn cursor_bot(win: LiveWindow<'_>, min_scroll: i32, set_topbot: bool) {
    let w = win.as_ptr();
    let old_top = win_read(win, win::TOPLINE);
    let old_skip = win_read(win, win::SKIPCOL);
    let old_fill = win_read(win, win::TOPFILL);
    let old_bot = win_read(win, win::BOTLINE);
    let old_valid = win_flags_get(win);
    let old_empty = win_read(win, win::EMPTY_ROWS);
    let cln = cursor_pos(win).line;
    let sms = win_read(win, win::WRAP) != 0 && win_read(win, win::SMOOTHSCROLL) != 0;
    let view_height = win_read(win, win::VIEW_HEIGHT);
    let line_count_buf = win_buf_lines(win);
    let mut lo = LineOffset {
        line: 0,
        filler: 0,
        height: 0,
    };
    // SAFETY: `win` is a live `WindowRef`; viewport, fold, and buffer state are live.
    unsafe {
        if set_topbot {
            let mut used = 0;
            let mut last = cln;
            crate::value::window::eval_retired::reovim_window_folding(
                w,
                cln,
                ptr::null_mut(),
                &mut last,
            );
            win_write(win, win::BOTLINE, last + 1);
            lo.line = last + 1;
            loop {
                backwards(win, &mut lo, false);
                if lo.height == i32::MAX {
                    break;
                }
                if used + lo.height > view_height {
                    if sms && used < view_height {
                        let offset = used + lo.height - view_height;
                        used = view_height;
                        win_write(win, win::TOPFILL, lo.filler);
                        win_write(win, win::TOPLINE, lo.line);
                        win_write(win, win::SKIPCOL, reovim_skipcol_from_plines(win, offset));
                    }
                    break;
                }
                win_write(win, win::TOPFILL, lo.filler);
                win_write(win, win::TOPLINE, lo.line);
                used += lo.height;
            }
            empty_rows(win, used);
            win_flags_or(
                win,
                crate::cursor::VALID_BOTLINE | crate::cursor::VALID_BOTLINE_AP,
            );
            let cur_skip = win_read(win, win::SKIPCOL);
            if win_read(win, win::TOPLINE) != old_top
                || win_read(win, win::TOPFILL) != old_fill
                || cur_skip != old_skip
                || cur_skip != 0
            {
                win_flags_and_not(win, crate::cursor::VALID_WROW | crate::cursor::VALID_CROW);
                if cur_skip != old_skip {
                    win_redraw(win, 40);
                } else {
                    reset_skip(win);
                }
            }
        } else {
            validate_botline(win);
        }
        let mut used = plines::nofill(win, cln, true);
        let mut scrolled = 0;
        let botline_val = win_read(win, win::BOTLINE);
        if cln >= botline_val {
            scrolled = used;
            if cln == botline_val {
                scrolled -= win_read(win, win::EMPTY_ROWS);
            }
            if sms {
                let mut top_rows = plines::nofill(win, win_read(win, win::TOPLINE), false);
                let width1 = win_read(win, win::VIEW_WIDTH) - col_off(win);
                if width1 > 0 {
                    let width2 = width1 + col_off2(win);
                    let skip = win_read(win, win::SKIPCOL);
                    let skip_rows = if skip > width1 {
                        (skip - width1) / width2 + 1
                    } else {
                        i32::from(skip > 0)
                    };
                    top_rows -= skip_rows;
                    if top_rows > view_height {
                        scrolled += top_rows - view_height;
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
            cln,
            &mut lo.line,
            &mut bo.line,
        ) {
            lo.line = cln;
            bo.line = cln;
        }
        lo.filler = 0;
        bo.filler = 0;
        let fill_below = plines::fill(win, botline_val) - win_read(win, win::FILLER_ROWS);
        let mut extra = 0;
        let so = crate::options::reovim_get_scrolloff_value(w);
        let wanted = || {
            if reovim_base::editor_globals::mouse_dragging() > 0 {
                i64::from(reovim_base::editor_globals::mouse_dragging() - 1)
            } else {
                so
            }
        };
        while lo.line > 1 {
            if (((scrolled <= 0 || scrolled >= min_scroll) && i64::from(extra) >= wanted())
                || bo.line + 1 > line_count_buf)
                && lo.line <= botline_val
                && (lo.line < botline_val || lo.filler >= fill_below)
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
            if used > view_height {
                break;
            }
            if lo.line >= botline_val && (lo.line > botline_val || lo.filler <= fill_below) {
                scrolled += lo.height;
                if lo.line == botline_val && previous > win_read(curwin(), win::BOTLINE) {
                    scrolled -= win_read(win, win::EMPTY_ROWS);
                }
            }
            if bo.line < line_count_buf {
                let previous = bo.line;
                forwards(win, &mut bo);
                used += bo.height;
                if used > view_height {
                    break;
                }
                if i64::from(extra) < wanted() || scrolled < min_scroll {
                    extra += bo.height;
                    if bo.line >= botline_val
                        || (bo.line + 1 == botline_val
                            && bo.filler > win_read(win, win::FILLER_ROWS))
                    {
                        scrolled += bo.height;
                        let cur_botline = win_read(curwin(), win::BOTLINE);
                        if bo.line >= cur_botline && previous < cur_botline {
                            scrolled -= win_read(win, win::EMPTY_ROWS);
                        }
                    }
                }
            }
        }
        let line_count = if scrolled <= 0 {
            0
        } else if used > view_height {
            used
        } else {
            let mut count = 0;
            bo.filler = win_read(win, win::TOPFILL);
            bo.line = win_read(win, win::TOPLINE) - 1;
            let mut n = 0;
            while n < scrolled && bo.line < botline_val {
                forwards(win, &mut bo);
                n += bo.height;
                count += 1;
            }
            if n < scrolled { 9999 } else { count }
        };
        if line_count >= view_height && line_count > min_scroll {
            halfway(win, false, true);
        } else if line_count > 0 {
            up(win, if sms { scrolled } else { line_count }, true);
        }
    }
    if win_read(win, win::TOPLINE) == old_top
        && win_read(win, win::SKIPCOL) == old_skip
        && set_topbot
    {
        win_write(win, win::BOTLINE, old_bot);
        win_write(win, win::EMPTY_ROWS, old_empty);
        win_write(win, win::VALID, old_valid);
    }
    win_flags_or(win, crate::cursor::VALID_TOPLINE);
    win_write(win, win::VIEWPORT_INVALID, true);
    if set_topbot {
        correct_sms(win);
    }
}
scroll!(reovim_scroll_cursor_bot,(w:*mut c_void,min_scroll:i32,set_topbot:bool)->(),s,{cursor_bot(WindowRef::from_raw_unchecked(w).as_live(),min_scroll,set_topbot)});
pub(crate) fn update_top(win: LiveWindow<'_>) {
    if reovim_base::editor_globals::skip_update_topline() {
        return;
    }
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; grid, scrolloff, and viewport state are live.
    unsafe {
        let mut check_bot = false;
        let local = win.field_ptr(win::SCROLLOFF);
        let so = if *local >= 0 {
            local
        } else {
            reovim_base::option_values::SCROLLOFF.as_ptr()
        };
        let saved = *so;
        let view_height = win_read(win, win::VIEW_HEIGHT);
        if (*crate::startup::globals_retired::default_grid
            .get()
            .cast::<crate::value::abi_types::ScreenGrid>())
        .chars
        .is_null()
            || view_height == 0
        {
            check_cursor_lnum(win);
            let cur_line = cursor_pos(win).line;
            win_write(win, win::TOPLINE, cur_line);
            win_write(win, win::BOTLINE, cur_line);
            win_write(win, win::VIEWPORT_INVALID, true);
            win_write(win, win::SCROLLBIND_POS, 1);
            return;
        }
        check_moved(win);
        if win_flags_get(win) & 128 != 0 {
            return;
        }
        if reovim_base::editor_globals::mouse_dragging() > 0 {
            *so = i64::from(reovim_base::editor_globals::mouse_dragging() - 1);
        }
        let old_top = win_read(win, win::TOPLINE);
        let old_fill = win_read(win, win::TOPFILL);
        let b = win_buf(win);
        let line_count = buf_line_count(b);
        if line_count == 1 && with_buf_line(b, 1, |line| line.is_empty()) {
            if old_top != 1 {
                win_redraw(win, 40);
            }
            win_write(win, win::TOPLINE, 1);
            win_write(win, win::BOTLINE, 2);
            win_write(win, win::SKIPCOL, 0);
            win_flags_or(
                win,
                crate::cursor::VALID_BOTLINE | crate::cursor::VALID_BOTLINE_AP,
            );
            win_write(win, win::VIEWPORT_INVALID, true);
            win_write(win, win::SCROLLBIND_POS, 1);
        } else {
            let mut check_top = false;
            let cur_line = cursor_pos(win).line;
            let cur_skip = win_read(win, win::SKIPCOL);
            if old_top > 1 || cur_skip > 0 {
                if cur_line < old_top || top_offset(win) {
                    check_top = true;
                } else if cur_skip > 0 && cur_line == old_top {
                    let mut col = 0;
                    with_cursor_mut(win, |pos| {
                        plines::vvcol(win, pos, Some(&mut col), None, None);
                    });
                    let overlap = marker(win, -1);
                    if cur_skip + overlap > col {
                        check_top = true;
                    }
                }
            }
            if !check_top && old_fill > plines::fill(win, old_top) {
                check_top = true;
            }
            if check_top {
                let half = (view_height / 2 - 1).max(2);
                let mut n = 0i64;
                if lines_concealed(win) {
                    let mut line = cur_line;
                    while i64::from(line) < i64::from(old_top) + *so {
                        if line >= line_count {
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
                    n = i64::from(old_top) + *so - i64::from(cur_line);
                }
                if n >= i64::from(half) {
                    halfway(win, false, false);
                } else {
                    cursor_top(win, reovim_scrolljump_value(win), false);
                    check_bot = true;
                }
            } else {
                let mut folded_top = old_top;
                if crate::value::window::eval_retired::reovim_window_folding(
                    w,
                    old_top,
                    &mut folded_top,
                    ptr::null_mut(),
                ) {
                    win_write(win, win::TOPLINE, folded_top);
                }
                check_bot = true;
            }
        }
        if check_bot {
            // An approximate botline is good enough here. A resized window relies on it:
            // it keeps the topline of `scroll_to_fraction`, without 'scrolloff'.
            if win_flags_get(win) & crate::cursor::VALID_BOTLINE_AP == 0 {
                validate_botline(win);
            }
            let botline_val = win_read(win, win::BOTLINE);
            if botline_val <= line_count {
                let cur_line = cursor_pos(win).line;
                if cur_line < botline_val {
                    if i64::from(cur_line) >= i64::from(botline_val) - *so || lines_concealed(win) {
                        let mut n = win_read(win, win::EMPTY_ROWS);
                        let mut lo = LineOffset {
                            line: cur_line,
                            filler: 0,
                            height: 0,
                        };
                        crate::value::window::eval_retired::reovim_window_folding(
                            w,
                            lo.line,
                            ptr::null_mut(),
                            &mut lo.line,
                        );
                        n += win_read(win, win::FILLER_ROWS);
                        while lo.line < botline_val && (lo.line + 1 < botline_val || lo.filler == 0)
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
                    if lines_concealed(win) {
                        let mut line = cur_line;
                        while i64::from(line) >= i64::from(botline_val) - *so {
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
                            if n > i64::from(view_height + 1) {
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
                        n = i64::from(cur_line - botline_val + 1) + *so;
                    }
                    if n <= i64::from(view_height + 1) {
                        cursor_bot(win, reovim_scrolljump_value(win), false);
                    } else {
                        halfway(win, false, false);
                    }
                }
            }
        }
        win_flags_or(win, crate::cursor::VALID_TOPLINE);
        win_write(win, win::VIEWPORT_INVALID, true);
        anchored(w);
        if win_read(win, win::TOPLINE) != old_top || win_read(win, win::TOPFILL) != old_fill {
            reovim_base::editor_globals::set_dollar_vcol(-1);
            win_redraw(win, 10);
            if win_read(win, win::SMOOTHSCROLL) == 0 {
                reset_skip(win);
            } else if win_read(win, win::SKIPCOL) != 0 {
                win_redraw(win, 35);
            }
            if cursor_pos(win).line == win_read(win, win::TOPLINE) {
                columns_win(win, true);
            }
        }
        *so = saved;
    }
}
scroll!(reovim_update_topline,(w:*mut c_void)->(),s,{update_top(WindowRef::from_raw_unchecked(w).as_live())});
/// Safe `WindowRef` entry point for updating a window's topline.
pub(crate) fn update_topline_win(win: LiveWindow<'_>) {
    update_top(win);
}
pub(crate) fn columns_win(win: LiveWindow<'_>, may_scroll: bool) {
    let w = win.as_ptr();
    update_top(win);
    if win_flags_get(win) & 16 == 0 {
        cursor_rows(win);
    }
    let (mut start, mut end) = (0, 0);
    if win_read(win, win::CLINE_FOLDED) {
        start = win_read(win, win::LEFTCOL);
        win_write(win, win::VIRTUAL_COLUMN, start);
        end = start;
    } else {
        let mut vcol = win_read(win, win::VIRTUAL_COLUMN);
        with_cursor_mut(win, |pos| {
            plines::vvcol(win, pos, Some(&mut start), Some(&mut vcol), Some(&mut end));
        });
        win_write(win, win::VIRTUAL_COLUMN, vcol);
    }
    if start > reovim_base::editor_globals::dollar_vcol() {
        reovim_base::editor_globals::set_dollar_vcol(-1);
    }
    let mut extra = col_off(win);
    // Without text columns a line can reach the end of the column range: columns wrap, as in nvim.
    win_write(
        win,
        win::WCOL,
        win_read(win, win::VIRTUAL_COLUMN).wrapping_add(extra),
    );
    end = end.wrapping_add(extra);
    win_write(win, win::WROW, win_read(win, win::CLINE_ROW));
    let view_width = win_read(win, win::VIEW_WIDTH);
    let view_height = win_read(win, win::VIEW_HEIGHT);
    let width1 = view_width - extra;
    let mut width2 = 0;
    let mut did_sub = false;
    let previous = win_read(win, win::SKIPCOL);
    // SAFETY: `win` is a live `WindowRef`; sidescroll, scrolloff, plines, and gridview state are live.
    unsafe {
        if width1 <= 0 {
            win_write(win, win::WCOL, view_width - 1);
            win_write(
                win,
                win::WROW,
                view_height
                    - 1
                    - if win_read(win, win::WRAP) != 0 {
                        0
                    } else {
                        win_read(win, win::EMPTY_ROWS)
                    },
            );
        } else if win_read(win, win::WRAP) != 0 && view_width != 0 {
            width2 = width1 + col_off2(win);
            if cursor_pos(win).line == win_read(win, win::TOPLINE)
                && previous > 0
                && win_read(win, win::WCOL) >= previous
            {
                let sub = if previous <= width1 {
                    width2
                } else {
                    width2 * ((previous - width1) / width2 + 1)
                };
                win_write(win, win::WCOL, win_read(win, win::WCOL) - sub);
                did_sub = true;
            }
            let wcol = win_read(win, win::WCOL);
            if wcol >= view_width {
                let n = (wcol - view_width) / width2 + 1;
                win_write(win, win::WCOL, wcol - n * width2);
                win_write(win, win::WROW, win_read(win, win::WROW) + n);
            }
        } else if may_scroll && !win_read(win, win::CLINE_FOLDED) {
            let siso = crate::options::lifecycle::reovim_get_sidescrolloff_value(w);
            let leftcol = win_read(win, win::LEFTCOL);
            let left = i64::from(start - leftcol) - siso;
            let right = i64::from(end - leftcol) - (i64::from(view_width) - siso) + 1;
            if left < 0 || right > 0 {
                let mut diff = if left < 0 { -left } else { right };
                let new_left = if reovim_base::option_values::SIDESCROLL.get() == 0
                    || diff >= i64::from(width1 / 2)
                    || right >= left
                {
                    win_read(win, win::WCOL) - extra - width1 / 2
                } else {
                    if diff < reovim_base::option_values::SIDESCROLL.get() {
                        diff = reovim_base::option_values::SIDESCROLL.get();
                    }
                    if left < 0 {
                        leftcol - diff as i32
                    } else {
                        leftcol + diff as i32
                    }
                }
                .max(0);
                if new_left != leftcol {
                    win_write(win, win::LEFTCOL, new_left);
                    anchored(w);
                    win_redraw(win, 40);
                }
            }
            win_write(
                win,
                win::WCOL,
                win_read(win, win::WCOL) - win_read(win, win::LEFTCOL),
            );
        } else {
            let wcol = win_read(win, win::WCOL);
            let leftcol = win_read(win, win::LEFTCOL);
            win_write(
                win,
                win::WCOL,
                if wcol > leftcol { wcol - leftcol } else { 0 },
            );
        }
        let cur_line = cursor_pos(win).line;
        let fill_add = if cur_line == win_read(win, win::TOPLINE) {
            win_read(win, win::TOPFILL)
        } else {
            plines::fill(win, cur_line)
        };
        win_write(win, win::WROW, win_read(win, win::WROW) + fill_add);
        let mut plines = 0;
        let so = crate::options::reovim_get_scrolloff_value(w);
        let wrow = win_read(win, win::WROW);
        let past = wrow >= view_height
            || ((previous > 0 || i64::from(wrow) + so >= i64::from(view_height)) && {
                plines = plines::nofill(win, cur_line, false);
                plines > view_height
            });
        if past
            && view_height != 0
            && cur_line == win_read(win, win::TOPLINE)
            && width2 > 0
            && view_width != 0
        {
            extra = 0;
            if i64::from(win_read(win, win::SKIPCOL)) + so * i64::from(width2)
                > i64::from(win_read(win, win::VIRTUAL_COLUMN))
            {
                extra = 1;
            }
            if plines == 0 {
                plines = plines::plines_win(win, cur_line, false);
            }
            plines -= 1;
            let mut n = if i64::from(plines) > i64::from(win_read(win, win::WROW)) + so {
                (i64::from(win_read(win, win::WROW)) + so) as i32
            } else {
                plines
            };
            if i64::from(n) >= i64::from(view_height + win_read(win, win::SKIPCOL) / width2) - so {
                extra += 2;
            }
            if extra == 3 || i64::from(view_height) <= so * 2 {
                n = win_read(win, win::VIRTUAL_COLUMN) / width2;
                n = if n > view_height / 2 {
                    n - view_height / 2
                } else {
                    0
                };
                n = n.min(plines - view_height + 1);
                win_write(
                    win,
                    win::SKIPCOL,
                    if n > 0 { width1 + (n - 1) * width2 } else { 0 },
                );
            } else if extra == 1 {
                extra = ((i64::from(win_read(win, win::SKIPCOL)) + so * i64::from(width2)
                    - i64::from(win_read(win, win::VIRTUAL_COLUMN))
                    + i64::from(width2 - 1))
                    / i64::from(width2)) as i32;
                if extra > 0 {
                    let cur_skip = win_read(win, win::SKIPCOL);
                    if extra * width2 > cur_skip {
                        extra = cur_skip / width2;
                    }
                    win_write(win, win::SKIPCOL, cur_skip - extra * width2);
                }
            } else if extra == 2 {
                end = (n - view_height + 1) * width2;
                let vcol = win_read(win, win::VIRTUAL_COLUMN);
                while end > vcol {
                    end -= width2;
                }
                win_write(win, win::SKIPCOL, win_read(win, win::SKIPCOL).max(end));
            }
            let cur_skip = win_read(win, win::SKIPCOL);
            let row_sub = if did_sub {
                (cur_skip - previous) / width2
            } else {
                cur_skip / width2
            };
            win_write(win, win::WROW, win_read(win, win::WROW) - row_sub);
            if win_read(win, win::WROW) >= view_height {
                extra = win_read(win, win::WROW) - view_height + 1;
                win_write(
                    win,
                    win::SKIPCOL,
                    win_read(win, win::SKIPCOL) + extra * width2,
                );
                win_write(win, win::WROW, win_read(win, win::WROW) - extra);
            }
            extra = (previous - win_read(win, win::SKIPCOL)) / width2;
            if !(*win
                .field_ptr(win::GRIDVIEW)
                .cast::<crate::value::abi_types::GridView>())
            .target
            .is_null()
            {
                crate::upcalls_l6_screen::reovim_upcall_l6s_win_scroll_lines(w, 0, extra);
            }
        } else if win_read(win, win::SMOOTHSCROLL) == 0 {
            win_write(win, win::SKIPCOL, 0);
        }
    }
    if previous != win_read(win, win::SKIPCOL) {
        win_redraw(win, 35);
    }
    redraw_column(win);
    win_write(win, win::VALID_LEFTCOL, win_read(win, win::LEFTCOL));
    win_write(win, win::VALID_SKIPCOL, win_read(win, win::SKIPCOL));
    win_flags_or(
        win,
        crate::cursor::VALID_WCOL | crate::cursor::VALID_WROW | crate::cursor::VALID_VIRTCOL,
    );
}
scroll!(reovim_curs_columns,(w:*mut c_void,may_scroll:i32)->(),s,{columns_win(WindowRef::from_raw_unchecked(w).as_live(),may_scroll!=0)});

pub use reovim_curs_columns as curs_columns;
pub(crate) use reovim_update_topline as update_topline;

#[cfg(test)]
mod scroll_safe_tests {
    use super::{
        CursorbindState, SmsTargetInputs, compute_sms_target_col, smooth_scroll_fix_count,
        virtual_col_byte_index,
    };
    use crate::value::mbyte::Position;
    use reovim_state::typed_refs::WindowRef;

    #[test]
    fn cursorbind_state_detects_window_and_position_changes() {
        let mut st = CursorbindState::empty();
        let w1 = WindowRef::from_raw(core::ptr::without_provenance_mut(0x1000));
        let w2 = WindowRef::from_raw(core::ptr::without_provenance_mut(0x2000));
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

    #[test]
    fn full_rows_of_a_line_end_for_every_row_width() {
        use super::sms_full_rows;
        let stepwise = |mut size: i32, width: i32| {
            let mut rows = 0;
            while size > width {
                size = size.wrapping_sub(width);
                rows += 1;
            }
            rows
        };
        for width in [1, 2, 7, -1_000_000_000, -700_000_001] {
            for size in [-3, 0, 1, 2, 3, 13, 14, 15, 100_000] {
                assert_eq!(
                    sms_full_rows(size, width),
                    stepwise(size, width),
                    "{size} {width}"
                );
            }
        }
        assert_eq!(sms_full_rows(i32::MAX, 0), 0);
        assert_eq!(sms_full_rows(i32::MAX, -1), 1);
    }

    #[test]
    fn virtual_col_byte_index_handles_empty_ascii_and_utf8_tail() {
        assert_eq!(virtual_col_byte_index(b"\0", 0), 0);
        assert_eq!(virtual_col_byte_index(b"abc\0", 0), 1);
        assert_eq!(virtual_col_byte_index(b"abc\0", 2), 3);
        assert_eq!(virtual_col_byte_index(b"ab\0", 2), 2);
        // UTF-8 multi-byte character "é" (0xC3 0xA9) at offset 1..3; landing on NUL backs up to head.
        assert_eq!(virtual_col_byte_index(b"a\xc3\xa9\0", 3), 2);
    }

    #[test]
    fn compute_sms_target_col_clamps_above_and_below_visible_rows() {
        // Cursor left of `skip + overlap` advances into the visible band.
        assert_eq!(
            compute_sms_target_col(SmsTargetInputs {
                col: 5,
                so: 0,
                width1: 20,
                width2: 20,
                view_height: 5,
                topline: 2,
                skip: 20,
                overlap: 3,
                line_size: 200,
            }),
            25
        );
        // Cursor past `bot` retreats by `width2`.
        assert_eq!(
            compute_sms_target_col(SmsTargetInputs {
                col: 125,
                so: 1,
                width1: 20,
                width2: 20,
                view_height: 5,
                topline: 2,
                skip: 20,
                overlap: 3,
                line_size: 200,
            }),
            85
        );
    }

    #[test]
    fn smooth_scroll_fix_count_computes_direction_and_step_count() {
        let mut called = false;
        let (fixdir, count) = smooth_scroll_fix_count(-1, 10, 8, 40, 20, 20, || {
            called = true;
            100
        });
        assert!(called);
        assert_eq!((fixdir, count), (1, 3));

        let (fixdir_same, count_same) =
            smooth_scroll_fix_count(-1, 10, 9, 45, 20, 20, || unreachable!());
        assert_eq!((fixdir_same, count_same), (-1, 2));
    }
}
