//! Cursor validity and viewport dimensions compose canonical text and redraw owners.
pub mod scroll;
use super::{field, load, plines};
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowRef, buf, tab, win};
#[inline]
pub(super) fn scrolljump_ptr() -> *const i64 {
    crate::startup::globals_retired::p_sj
        .get()
        .cast_const()
        .cast()
}
#[inline]
fn current_buf_ptr() -> *mut *mut c_void {
    crate::startup::globals_retired::curbuf.get().cast()
}
const W_P_LCS_PREC: usize = 208;
pub(crate) use crate::value::abi_types::W_VALID_CURSOR;
macro_rules! viewport {
    (safe $symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
        viewport!(@emit [] $symbol,($($arg:$ty),*)->$ret,$body);
    };
    ($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
        viewport!(@emit [unsafe] $symbol,($($arg:$ty),*)->$ret,$body);
    };
    (@emit [$($uns:tt)*] $symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
        /// # Safety
        /// Borrowed editor state and reentrant services obey the corresponding Native function contract.
        pub $($uns)* fn $symbol($($arg:$ty),*)->$ret {
            // SAFETY: Caller / single-threaded editor runtime upholds the viewport contract.
            unsafe{$body}
        }
    };
}
pub(super) fn position(w: WindowRef) -> *mut Position {
    // SAFETY: `w` is a live `WindowRef`; `win_cursor()` is the `w_cursor` field offset.
    unsafe { field(w.as_ptr(), crate::value::window::host::win_cursor()) }
}
pub(super) fn buffer(w: WindowRef) -> *mut c_void {
    // SAFETY: `w` is a valid live `WindowRef`; `win::BUFFER` is the `w_buffer` field offset.
    unsafe { w.read(win::BUFFER).cast() }
}
pub(super) fn flags(w: WindowRef) -> *mut i32 {
    // SAFETY: `w` is a live `WindowRef`; `win::VALID` is the `w_valid` field offset.
    unsafe { w.field(win::VALID) }
}
use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later as redraw;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ColOffsetInputs {
    has_number_or_status: bool,
    has_statuscolumn: bool,
    number_width: i32,
    is_cmdwin: bool,
    fold_cols: i32,
    sign_width: i32,
    cpo_n: bool,
}

fn compute_number_col(
    has_number_or_status: bool,
    has_statuscolumn: bool,
    number_width: i32,
) -> i32 {
    if has_number_or_status {
        number_width + i32::from(!has_statuscolumn)
    } else {
        0
    }
}

fn compute_col_offsets(input: ColOffsetInputs) -> (i32, i32) {
    let number = compute_number_col(
        input.has_number_or_status,
        input.has_statuscolumn,
        input.number_width,
    );
    let first = number + i32::from(input.is_cmdwin) + input.fold_cols + input.sign_width * 2;
    let continuation = if number != 0 && input.cpo_n {
        number
    } else {
        0
    };
    (first, continuation)
}

fn compute_sms_marker(extra: i32, has_showbreak: bool, has_list_precedes: bool) -> i32 {
    if has_showbreak {
        return 0;
    }
    if has_list_precedes {
        return 1;
    }
    if extra > 3 { 0 } else { 3 - extra }
}

pub(crate) fn col_off(win: WindowRef) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; screen/window helpers are live on the editor thread.
    unsafe {
        let status = win.read(win::STATUSCOLUMN);
        let has_statuscolumn = *status != 0;
        let has_number_or_status =
            win.read(win::NUMBER) != 0 || win.read(win::RELATIVENUMBER) != 0 || has_statuscolumn;
        let number_width = if has_number_or_status {
            crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(w)
        } else {
            0
        };
        let fold_cols = crate::value::window::reovim_win_fdccol_count(w);
        compute_col_offsets(ColOffsetInputs {
            has_number_or_status,
            has_statuscolumn,
            number_width,
            is_cmdwin: w == *crate::value::window::host::command_win(),
            fold_cols,
            sign_width: win.read(win::SIGN_WIDTH),
            cpo_n: false,
        })
        .0
    }
}
pub(crate) fn col_off2(win: WindowRef) -> i32 {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` and `p_cpo` is initialized.
    unsafe {
        let status = win.read(win::STATUSCOLUMN);
        let has_statuscolumn = *status != 0;
        let has_number_or_status =
            win.read(win::NUMBER) != 0 || win.read(win::RELATIVENUMBER) != 0 || has_statuscolumn;
        let cpo = *crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast::<*const u8>();
        let cpo_n = core::ffi::CStr::from_ptr(cpo.cast())
            .to_bytes()
            .contains(&b'n');
        let number_width = if has_number_or_status && cpo_n {
            crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(w)
        } else {
            0
        };
        if has_number_or_status && cpo_n {
            compute_number_col(true, has_statuscolumn, number_width)
        } else {
            0
        }
    }
}
// Fixed fold columns have no fold-update callback. Keep the pair local;
// automatic columns can reenter user code and must retain separate reads.
pub(crate) fn col_offsets(win: WindowRef) -> (i32, i32) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` and `p_cpo` is initialized.
    unsafe {
        let fold = *win.read(win::FOLDCOLUMN).cast_const();
        if fold == b'a' {
            return (col_off(win), col_off2(win));
        }
        let status = win.read(win::STATUSCOLUMN);
        let has_statuscolumn = *status != 0;
        let has_number_or_status =
            win.read(win::NUMBER) != 0 || win.read(win::RELATIVENUMBER) != 0 || has_statuscolumn;
        let number_width = if has_number_or_status {
            crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(w)
        } else {
            0
        };
        let cpo = *crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast::<*const u8>();
        let cpo_n = core::ffi::CStr::from_ptr(cpo.cast())
            .to_bytes()
            .contains(&b'n');
        compute_col_offsets(ColOffsetInputs {
            has_number_or_status,
            has_statuscolumn,
            number_width,
            is_cmdwin: w == *crate::value::window::host::command_win(),
            fold_cols: i32::from(fold) - i32::from(b'0'),
            sign_width: win.read(win::SIGN_WIDTH),
            cpo_n,
        })
    }
}
pub(super) fn redraw_column(win: WindowRef) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; redraw/visual globals are live on the editor thread.
    unsafe {
        if w == *crate::value::window::host::current_win()
            && win.read(win::CONCEAL) > 0
            && crate::upcalls_l6_screen::reovim_upcall_l6s_conceal_cursor_line(w)
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline(w, (*position(win)).line);
        }
        if *flags(win) & crate::cursor::VALID_VIRTCOL != 0 {
            return;
        }
        if win.read(win::CURSORCOLUMN) != 0 {
            redraw(w, 35);
        } else if win.read(win::CURSORLINE) != 0 && win.read(win::CURSORLINE_FLAGS) & 2 != 0 {
            redraw(w, 10);
        }
        if reovim_base::editor_globals::visual_active()
            && win.read(win::BUFFER).cast() == *current_buf_ptr()
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(*current_buf_ptr(), 20);
        }
    }
}
fn redraw_line(win: WindowRef) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; redraw upcalls are live on the editor thread.
    unsafe {
        if *flags(win) & crate::cursor::VALID_CROW != 0 {
            return;
        }
        if win.read(win::RELATIVENUMBER) != 0
            || crate::upcalls_l6_screen::reovim_upcall_l6s_win_cursorline_standout(w)
        {
            redraw(w, 10);
        }
    }
}
fn changed(win: WindowRef) {
    super::win_write(win, win::LINES_VALID, 0);
    super::win_flags_and_not(
        win,
        crate::cursor::VALID_WROW
            | crate::cursor::VALID_WCOL
            | crate::cursor::VALID_VIRTCOL
            | crate::cursor::VALID_CHEIGHT
            | crate::cursor::VALID_CROW
            | crate::cursor::VALID_TOPLINE
            | crate::cursor::VALID_BOTLINE
            | crate::cursor::VALID_BOTLINE_AP,
    );
    super::win_redraw(win, 40);
}
pub(crate) fn check_moved(win: WindowRef) {
    let w = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef`; cursor/conceal/decor state is live on the editor thread.
    unsafe {
        let p = position(win);
        let old = win.field(win::VALID_CURSOR);
        if (*p).line != (*old).line {
            *flags(win) &= !(crate::cursor::VALID_WROW
                | crate::cursor::VALID_WCOL
                | crate::cursor::VALID_VIRTCOL
                | crate::cursor::VALID_CHEIGHT
                | crate::cursor::VALID_CROW
                | crate::cursor::VALID_TOPLINE);
            if w == *crate::value::window::host::current_win()
                && (*old).line > 0
                && win.read(win::CONCEAL) >= 2
                && !crate::upcalls_l6_screen::reovim_upcall_l6s_conceal_cursor_line(w)
                && (crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    (*p).line - 1,
                    true,
                ) || crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                    w,
                    (*old).line - 1,
                    true,
                ))
            {
                changed(win);
            }
            *old = *p;
            *win.field(win::VALID_LEFTCOL) = win.read(win::LEFTCOL);
            *win.field(win::VALID_SKIPCOL) = win.read(win::SKIPCOL);
            *win.field(win::VIEWPORT_INVALID) = true;
        } else if win.read(win::SKIPCOL) != win.read(win::VALID_SKIPCOL) {
            *flags(win) &= !(crate::cursor::VALID_WROW
                | crate::cursor::VALID_WCOL
                | crate::cursor::VALID_VIRTCOL
                | crate::cursor::VALID_CHEIGHT
                | crate::cursor::VALID_CROW
                | crate::cursor::VALID_BOTLINE
                | crate::cursor::VALID_BOTLINE_AP);
            *old = *p;
            *win.field(win::VALID_LEFTCOL) = win.read(win::LEFTCOL);
            *win.field(win::VALID_SKIPCOL) = win.read(win::SKIPCOL);
        } else if (*p).col != (*old).col
            || win.read(win::LEFTCOL) != win.read(win::VALID_LEFTCOL)
            || (*p).extra != (*old).extra
        {
            *flags(win) &= !(crate::cursor::VALID_WROW
                | crate::cursor::VALID_WCOL
                | crate::cursor::VALID_VIRTCOL);
            (*old).col = (*p).col;
            *win.field(win::VALID_LEFTCOL) = win.read(win::LEFTCOL);
            (*old).extra = (*p).extra;
            *win.field(win::VIEWPORT_INVALID) = true;
        }
    }
}
pub(crate) fn validate_vcol(win: WindowRef) {
    check_moved(win);
    if super::win_flags_get(win) & super::VALID_VIRTCOL != 0 {
        return;
    }
    let mut vcol = super::win_read(win, win::VIRTUAL_COLUMN);
    super::with_cursor_mut(win, |pos| {
        plines::vvcol(win, pos, None, Some(&mut vcol), None);
    });
    super::win_write(win, win::VIRTUAL_COLUMN, vcol);
    redraw_column(win);
    super::win_flags_or(win, super::VALID_VIRTCOL);
}
pub(super) fn validate_height(win: WindowRef) {
    check_moved(win);
    // SAFETY: `win` is a live `WindowRef`; `w_valid`, `w_cline_height`, and `w_cline_folded` are valid.
    unsafe {
        if *flags(win) & crate::cursor::VALID_CHEIGHT != 0 {
            return;
        }
        *win.field(win::CLINE_HEIGHT) = plines::reovim_plines_win_full(
            win.as_ptr(),
            (*position(win)).line,
            ptr::null_mut(),
            win.field(win::CLINE_FOLDED),
            true,
            true,
        );
        *flags(win) |= crate::cursor::VALID_CHEIGHT;
    }
}
use crate::value::window::reovim_win_check_anchored_floats as anchored;
pub(super) fn adjust_plines(win: WindowRef) -> i32 {
    // SAFETY: `win` is a live `WindowRef`; `w_skipcol` and `w_width` are valid fields.
    unsafe {
        let skip = win.read(win::SKIPCOL);
        if skip == 0 {
            return 0;
        }
        let width = win.read(win::VIEW_WIDTH) - col_off(win);
        let width2 = width + col_off2(win);
        if skip >= width && width2 > 0 {
            (skip - width) / width2 + 1
        } else {
            0
        }
    }
}
pub(super) fn correct_topline(
    win: WindowRef,
    n: i32,
    next: Option<&mut i32>,
    limit: bool,
    folded: Option<&mut bool>,
) -> i32 {
    let next_ptr = next.map_or(ptr::null_mut(), |p| p as *mut i32);
    let folded_ptr = folded.map_or(ptr::null_mut(), |p| p as *mut bool);
    // SAFETY: `win` is a live `WindowRef`; optional out-pointers come from valid `&mut` refs or null.
    unsafe {
        let mut rows =
            plines::reovim_plines_win_full(win.as_ptr(), n, next_ptr, folded_ptr, true, false);
        if n == win.read(win::TOPLINE) {
            rows -= adjust_plines(win);
        }
        if limit {
            rows.min(win.read(win::VIEW_HEIGHT))
        } else {
            rows
        }
    }
}
pub(super) fn empty_rows(win: WindowRef, used: i32) {
    // SAFETY: `win` is a live `WindowRef`; `w_empty_rows`, `w_filler_rows`, and buffer line count are live.
    unsafe {
        *win.field(win::FILLER_ROWS) = 0;
        if used == 0 {
            *win.field(win::EMPTY_ROWS) = 0;
        } else {
            *win.field(win::EMPTY_ROWS) = win.read(win::VIEW_HEIGHT) - used;
            if win.read(win::BOTLINE)
                <= BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)
            {
                *win.field(win::FILLER_ROWS) =
                    plines::reovim_win_get_fill(win.as_ptr(), win.read(win::BOTLINE));
                if win.read(win::EMPTY_ROWS) > win.read(win::FILLER_ROWS) {
                    *win.field(win::EMPTY_ROWS) -= win.read(win::FILLER_ROWS);
                } else {
                    *win.field(win::FILLER_ROWS) = win.read(win::EMPTY_ROWS);
                    *win.field(win::EMPTY_ROWS) = 0;
                }
            }
        }
    }
}
pub(super) fn botline(win: WindowRef) {
    check_moved(win);
    // SAFETY: `win` is a live `WindowRef`; buffer lines and anchored floats are live on the editor thread.
    unsafe {
        let (mut n, mut done) = if *flags(win) & crate::cursor::VALID_CROW != 0 {
            ((*position(win)).line, win.read(win::CLINE_ROW))
        } else {
            (win.read(win::TOPLINE), 0)
        };
        while n <= BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES) {
            let mut last = n;
            let mut folded = false;
            let rows = correct_topline(win, n, Some(&mut last), true, Some(&mut folded));
            if n <= (*position(win)).line && last >= (*position(win)).line {
                *win.field(win::CLINE_ROW) = done;
                *win.field(win::CLINE_HEIGHT) = rows;
                *win.field(win::CLINE_FOLDED) = folded;
                redraw_line(win);
                *flags(win) |= crate::cursor::VALID_CROW | crate::cursor::VALID_CHEIGHT;
            }
            if done + rows > win.read(win::VIEW_HEIGHT) {
                break;
            }
            done += rows;
            n = last + 1;
        }
        *win.field(win::BOTLINE) = n;
        *flags(win) |= crate::cursor::VALID_BOTLINE | crate::cursor::VALID_BOTLINE_AP;
        *win.field(win::VIEWPORT_INVALID) = true;
        empty_rows(win, done);
        anchored(win.as_ptr());
    }
}
pub(super) fn reset_skip(win: WindowRef) {
    if super::win_read(win, win::SKIPCOL) != 0 {
        super::win_write(win, win::SKIPCOL, 0);
        super::win_redraw(win, 35);
    }
}
pub(super) fn marker(win: WindowRef, mut extra: i32) -> i32 {
    // SAFETY: `win` is a live `WindowRef`; showbreak/list options are initialized.
    unsafe {
        if extra == -1 {
            extra = col_off(win) - col_off2(win);
        }
        let has_showbreak = *crate::options::reovim_get_showbreak_value(win.as_ptr()) != 0;
        let has_list_precedes =
            win.read(win::LIST) != 0 && load::<i32>(win.as_ptr(), W_P_LCS_PREC) != 0;
        compute_sms_marker(extra, has_showbreak, has_list_precedes)
    }
}
fn adjust_skip() {
    // SAFETY: Single-threaded editor runtime; `curwin` is a live `win_T`.
    unsafe {
        let current = || WindowRef::from_raw_unchecked(*crate::value::window::host::current_win());
        let cur = current();
        if cur.read(win::WRAP) == 0
            || cur.read(win::SMOOTHSCROLL) == 0
            || (*position(cur)).line != cur.read(win::TOPLINE)
        {
            return;
        }
        let width1 = cur.read(win::VIEW_WIDTH) - col_off(cur);
        if width1 <= 0 {
            return;
        }
        let width2 = width1 + col_off2(cur);
        let so = crate::options::reovim_get_scrolloff_value(cur.as_ptr());
        let scroll = if so == 0 {
            0
        } else {
            i64::from(width1) + (so - 1) * i64::from(width2)
        };
        validate_height(cur);
        if cur.read(win::CLINE_HEIGHT) == cur.read(win::VIEW_HEIGHT)
            && plines::reovim_plines_win(cur.as_ptr(), (*position(cur)).line, false)
                <= cur.read(win::VIEW_HEIGHT)
        {
            reset_skip(cur);
            return;
        }
        validate_vcol(cur);
        let overlap = marker(cur, cur.read(win::VIEW_WIDTH) - width2);
        let mut scrolled = false;
        while cur.read(win::SKIPCOL) > 0
            && i64::from(cur.read(win::VIRTUAL_COLUMN))
                < i64::from(cur.read(win::SKIPCOL) + overlap) + scroll
        {
            let amount = if cur.read(win::SKIPCOL) >= width1 + width2 {
                width2
            } else {
                width1
            };
            *cur.field(win::SKIPCOL) -= amount;
            scrolled = true;
        }
        if scrolled {
            validate_vcol(cur);
            redraw(cur.as_ptr(), 40);
            return;
        }
        let mut row = 0;
        let mut col = i64::from(cur.read(win::VIRTUAL_COLUMN)) + scroll;
        if scroll > 0 {
            let mut size = plines::reovim_linetabsize_eol(cur.as_ptr(), cur.read(win::TOPLINE));
            size = width1 + width2 * ((size - width1 + width2 - 1) / width2);
            while col > i64::from(size) {
                col -= i64::from(width2);
            }
        }
        col -= i64::from(cur.read(win::SKIPCOL));
        if col >= i64::from(width1) {
            col -= i64::from(width1);
            row += 1;
        }
        if col > i64::from(width2) {
            row += (col / i64::from(width2)) as i32;
        }
        if row >= cur.read(win::VIEW_HEIGHT) {
            if cur.read(win::SKIPCOL) == 0 {
                *cur.field(win::SKIPCOL) += width1;
                row -= 1;
            }
            if row >= cur.read(win::VIEW_HEIGHT) {
                *cur.field(win::SKIPCOL) += (row - cur.read(win::VIEW_HEIGHT)) * width2;
            }
            redraw(cur.as_ptr(), 40);
        }
    }
}
fn cache(win: WindowRef, index: i32) -> *mut crate::value::abi_types::WindowLine {
    // SAFETY: `win` is a live `WindowRef`; `index` is within `w_lines_valid`.
    unsafe {
        win.read(win::LINES)
            .cast::<crate::value::abi_types::WindowLine>()
            .add(index as usize)
    }
}
pub(super) fn cursor_rows(win: WindowRef) {
    // SAFETY: `win` is a live `WindowRef`; `w_lines` cache and buffer metadata are live.
    unsafe {
        let invalid = !crate::upcalls_l6_screen::reovim_upcall_l6s_redrawing()
            || win.read(win::LINES_VALID) == 0
            || (*cache(win, 0)).line > win.read(win::TOPLINE);
        let mut i = 0;
        *win.field(win::CLINE_ROW) = 0;
        let mut n = win.read(win::TOPLINE);
        while n < (*position(win)).line {
            let mut valid = false;
            if !invalid && i < win.read(win::LINES_VALID) {
                if (*cache(win, i)).line < n || !(*cache(win, i)).valid {
                    i += 1;
                    continue;
                }
                if (*cache(win, i)).line == n {
                    let b = BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast());
                    if !b.read(buf::MOD_SET)
                        || (*cache(win, i)).last_line < (*position(win)).line
                        || b.read(buf::MOD_TOP) > (*cache(win, i)).last_line + 1
                    {
                        valid = true;
                    }
                } else if (*cache(win, i)).line > n {
                    i -= 1;
                }
            }
            if valid
                && (n != win.read(win::TOPLINE)
                    || (win.read(win::SKIPCOL) == 0 && !plines::reovim_win_may_fill(win.as_ptr())))
            {
                n = (*cache(win, i)).last_line + 1;
                if n > (*position(win)).line {
                    break;
                }
                *win.field(win::CLINE_ROW) += i32::from((*cache(win, i)).rows);
            } else {
                let mut last = n;
                let mut folded = false;
                let rows = correct_topline(win, n, Some(&mut last), true, Some(&mut folded));
                n = last + 1;
                if n + i32::from(
                    crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        win.as_ptr(),
                        n - 1,
                        false,
                    ),
                ) > (*position(win)).line
                {
                    break;
                }
                *win.field(win::CLINE_ROW) += rows;
            }
            i += 1;
        }
        check_moved(win);
        if *flags(win) & crate::cursor::VALID_CHEIGHT == 0 {
            if invalid
                || i == win.read(win::LINES_VALID)
                || (i < win.read(win::LINES_VALID)
                    && (!(*cache(win, i)).valid || (*cache(win, i)).line != (*position(win)).line))
            {
                *win.field(win::CLINE_HEIGHT) = plines::reovim_plines_win_full(
                    win.as_ptr(),
                    (*position(win)).line,
                    ptr::null_mut(),
                    win.field(win::CLINE_FOLDED),
                    true,
                    true,
                );
            } else if i > win.read(win::LINES_VALID) {
                *win.field(win::CLINE_HEIGHT) = 0;
                *win.field(win::CLINE_FOLDED) =
                    crate::value::window::eval_retired::reovim_window_folding(
                        win.as_ptr(),
                        (*position(win)).line,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
            } else {
                *win.field(win::CLINE_HEIGHT) = i32::from((*cache(win, i)).rows);
                *win.field(win::CLINE_FOLDED) = (*cache(win, i)).folded;
            }
        }
        redraw_line(win);
        *flags(win) |= crate::cursor::VALID_CROW | crate::cursor::VALID_CHEIGHT;
    }
}
viewport!(reovim_win_col_off,(w:*mut c_void)->i32,h,{col_off(WindowRef::from_raw_unchecked(w))});
viewport!(reovim_win_col_off2,(w:*mut c_void)->i32,h,{col_off2(WindowRef::from_raw_unchecked(w))});
pub(crate) fn set_valid_virtcol(win: WindowRef, col: i32) {
    super::win_write(win, win::VIRTUAL_COLUMN, col);
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    unsafe {
        redraw_column(win);
        *flags(win) |= crate::cursor::VALID_VIRTCOL;
    }
}
viewport!(reovim_set_valid_virtcol,(w:*mut c_void,col:i32)->(),h,{set_valid_virtcol(WindowRef::from_raw_unchecked(w),col);});
pub fn reovim_update_curswant() {
    if super::win_read(super::curwin(), win::SET_CURSWANT) != 0 {
        reovim_update_curswant_force();
    }
}
pub fn reovim_update_curswant_force() {
    let win = super::curwin();
    validate_vcol(win);
    super::win_write(
        win,
        win::CURSWANT,
        super::win_read(win, win::VIRTUAL_COLUMN),
    );
    super::win_write(win, win::SET_CURSWANT, 0);
}
viewport!(reovim_check_cursor_moved,(w:*mut c_void)->(),h,{check_moved(WindowRef::from_raw_unchecked(w))});
viewport!(reovim_changed_window_setting,(w:*mut c_void)->(),h,{changed(WindowRef::from_raw_unchecked(w))});
viewport!(safe reovim_changed_window_setting_all,()->(),h,{
    let mut t=*crate::value::window::host::first_tab();while !t.is_null(){let mut w=if t==*crate::value::window::host::current_tab(){*crate::value::window::host::first_win()}else{TabpageRef::from_raw_unchecked(t).read(tab::FIRST)};while !w.is_null(){let win=WindowRef::from_raw_unchecked(w);changed(win);w=win.read(win::NEXT).cast();}t=TabpageRef::from_raw_unchecked(t).read(tab::NEXT).cast();}
});
viewport!(reovim_changed_cline_bef_curs,(w:*mut c_void)->(),h,{*flags(WindowRef::from_raw_unchecked(w))&=!(1|2|4|16|8|128);});
pub fn reovim_changed_line_abv_curs() {
    super::win_flags_and_not(
        super::curwin(),
        crate::cursor::VALID_WROW
            | crate::cursor::VALID_WCOL
            | crate::cursor::VALID_VIRTCOL
            | crate::cursor::VALID_CROW
            | crate::cursor::VALID_CHEIGHT
            | crate::cursor::VALID_TOPLINE,
    );
}
viewport!(reovim_changed_line_abv_curs_win,(w:*mut c_void)->(),h,{*flags(WindowRef::from_raw_unchecked(w))&=!(1|2|4|16|8|128);});
viewport!(reovim_invalidate_botline_win,(w:*mut c_void)->(),h,{*flags(WindowRef::from_raw_unchecked(w))&=!(32|64);});
viewport!(reovim_approximate_botline_win,(w:*mut c_void)->(),h,{*flags(WindowRef::from_raw_unchecked(w))&=!32;});
viewport!(reovim_check_topfill,(w:*mut c_void,down:bool)->(),h,{
    let win=WindowRef::from_raw_unchecked(w);
    if win.read(win::TOPFILL)>0{let rows=plines::reovim_plines_win_nofill(w,win.read(win::TOPLINE),true);
    if win.read(win::TOPFILL)+rows>win.read(win::VIEW_HEIGHT){if down&&win.read(win::TOPLINE)>1{*win.field(win::TOPLINE)-=1;*win.field(win::TOPFILL)=0;}else{*win.field(win::TOPFILL)=(win.read(win::VIEW_HEIGHT)-rows).max(0);}}}anchored(w);
});
viewport!(reovim_set_topline,(w:*mut c_void,n:i32)->(),h,{
    let win=WindowRef::from_raw_unchecked(w);let previous=win.read(win::TOPLINE);let mut n=n;crate::value::window::eval_retired::reovim_window_folding(w,n,&mut n,ptr::null_mut());
    *win.field(win::BOTLINE)+=n-win.read(win::TOPLINE);*win.field(win::BOTLINE)=win.read(win::BOTLINE).min(BufferRef::from_raw_unchecked(win.read(win::BUFFER).cast()).read(buf::LINES)+1);
    *win.field(win::TOPLINE)=n;*win.field(win::TOPLINE_WAS_SET)=1;if n!=previous{*win.field(win::TOPFILL)=0;}*flags(win)&=!(crate::cursor::VALID_WROW | crate::cursor::VALID_CROW | crate::cursor::VALID_BOTLINE | crate::cursor::VALID_TOPLINE);redraw(w,10);
});
viewport!(safe reovim_scrolljump_value,(win:WindowRef)->i32,_h,{if *scrolljump_ptr()>=0{*scrolljump_ptr() as i32}else{win.read(win::VIEW_HEIGHT)*(-*scrolljump_ptr()) as i32/100}});
viewport!(reovim_sms_marker_overlap,(w:*mut c_void,extra:i32)->i32,h,{marker(WindowRef::from_raw_unchecked(w),extra)});
pub fn reovim_skipcol_from_plines(win: WindowRef, offset: i32) -> i32 {
    let width = super::win_read(win, win::VIEW_WIDTH) - col_off(win);
    (if offset > 0 { width } else { 0 })
        + (if offset > 1 {
            (width + col_off2(win)) * (offset - 1)
        } else {
            0
        })
}
pub fn reovim_adjust_skipcol() {
    adjust_skip();
}
viewport!(reovim_validate_cursor_col,(w:*mut c_void)->(),h,{
    let win=WindowRef::from_raw_unchecked(w);validate_vcol(win);if *flags(win)&crate::cursor::VALID_WCOL!=0{return;}let off=col_off(win);let mut col=win.read(win::VIRTUAL_COLUMN)+off;let width=win.read(win::VIEW_WIDTH)-off+col_off2(win);
    if win.read(win::WRAP)!=0&&col>=win.read(win::VIEW_WIDTH)&&width>0{col-=((col-win.read(win::VIEW_WIDTH))/width+1)*width;}
    col=if col>win.read(win::LEFTCOL){col-win.read(win::LEFTCOL)}else{0};*win.field(win::WCOL)=col;*flags(win)|=crate::cursor::VALID_WCOL;
});
viewport!(reovim_validate_virtcol,(w:*mut c_void)->(),h,{validate_vcol(WindowRef::from_raw_unchecked(w))});
viewport!(reovim_validate_cheight,(w:*mut c_void)->(),h,{validate_height(WindowRef::from_raw_unchecked(w))});
/// Validate the cursor line number, movement state, and viewport columns for `win`.
pub fn validate_cursor_win(win: WindowRef) {
    crate::cursor::check_cursor_lnum(win);
    check_moved(win);
    if super::win_flags_get(win) & 3 != 3 {
        scroll::columns_win(win, true);
    }
}
viewport!(reovim_validate_cursor,(w:*mut c_void)->(),h,{validate_cursor_win(WindowRef::from_raw_unchecked(w));});
viewport!(reovim_validate_botline_win,(w:*mut c_void)->(),h,{let win=WindowRef::from_raw_unchecked(w);if *flags(win)&crate::cursor::VALID_BOTLINE==0{botline(win);}});
viewport!(reovim_set_empty_rows,(w:*mut c_void,used:i32)->(),h,{empty_rows(WindowRef::from_raw_unchecked(w),used)});
viewport!(reovim_plines_correct_topline,(w:*mut c_void,n:i32,next:*mut i32,limit:bool,folded:*mut bool)->i32,h,{correct_topline(WindowRef::from_raw_unchecked(w),n,next.as_mut(),limit,folded.as_mut())});
viewport!(reovim_cursor_valid,(w:*mut c_void)->i32,h,{let win=WindowRef::from_raw_unchecked(w);check_moved(win);i32::from(*flags(win)&crate::cursor::VALID_WROW | crate::cursor::VALID_WCOL==3)});

pub use reovim_set_topline as set_topline;
pub use reovim_validate_cursor as validate_cursor;
pub use reovim_win_col_off as win_col_off;

#[cfg(test)]
mod tests {
    use super::{ColOffsetInputs, compute_col_offsets, compute_number_col, compute_sms_marker};

    #[test]
    fn col_offsets_and_number_col_calculations() {
        assert_eq!(compute_number_col(false, false, 4), 0);
        assert_eq!(compute_number_col(true, false, 4), 5);
        assert_eq!(compute_number_col(true, true, 4), 4);

        assert_eq!(
            compute_col_offsets(ColOffsetInputs {
                has_number_or_status: true,
                has_statuscolumn: false,
                number_width: 4,
                is_cmdwin: true,
                fold_cols: 2,
                sign_width: 1,
                cpo_n: true,
            }),
            (10, 5)
        );
        assert_eq!(
            compute_col_offsets(ColOffsetInputs {
                has_number_or_status: true,
                has_statuscolumn: true,
                number_width: 3,
                is_cmdwin: false,
                fold_cols: 0,
                sign_width: 2,
                cpo_n: false,
            }),
            (7, 0)
        );
    }

    #[test]
    fn sms_marker_width_rules() {
        assert_eq!(compute_sms_marker(0, true, false), 0);
        assert_eq!(compute_sms_marker(0, false, true), 1);
        assert_eq!(compute_sms_marker(0, false, false), 3);
        assert_eq!(compute_sms_marker(2, false, false), 1);
        assert_eq!(compute_sms_marker(4, false, false), 0);
    }
}

pub mod retired;
