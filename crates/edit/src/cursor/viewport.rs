//! Cursor validity and viewport dimensions compose canonical text and redraw owners.
pub mod scroll;
use super::{field, load, plines};
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
#[inline]
pub(super) fn scrolljump_ptr() -> *const i64 {
    crate::startup::globals_retired::p_sj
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
fn current_buf_ptr() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curbuf).cast()
}
const W_P_LCS_PREC: usize = 208;
pub(crate) use crate::value::abi_types::W_VALID_CURSOR;
macro_rules! viewport {
 ($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$_h:ident,$body:block)=>{
 /// # Safety
 /// Borrowed editor state and reentrant services obey the corresponding Native function contract.
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret {unsafe{$body}}
 };
}
pub(super) unsafe fn position(w: *mut c_void) -> *mut Position {
    unsafe { field(w, crate::value::window::host::win_cursor()) }
}
pub(super) unsafe fn buffer(w: *mut c_void) -> *mut c_void {
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast()
    }
}
unsafe fn flags(w: *mut c_void) -> *mut i32 {
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VALID)
    }
}
unsafe fn redraw(w: *mut c_void, kind: i32) {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, kind) }
}
pub(crate) unsafe fn col_off(w: *mut c_void) -> i32 {
    unsafe {
        let status = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::STATUSCOLUMN);
        (if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::NUMBER)
            != 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                != 0
            || *status != 0
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(w) + i32::from(*status == 0)
        } else {
            0
        }) + i32::from(w == *crate::value::window::host::command_win())
            + crate::value::window::reovim_win_fdccol_count(w)
            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SIGN_WIDTH)
                * 2
    }
}
pub(crate) unsafe fn col_off2(w: *mut c_void) -> i32 {
    unsafe {
        let status = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::STATUSCOLUMN);
        if (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::NUMBER)
            != 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                != 0
            || *status != 0)
            && !crate::text_unicode::reovim_text_strchr(
                *crate::startup::globals_retired::p_cpo
                    .get()
                    .cast_const()
                    .cast::<*mut u8>(),
                i32::from(b'n'),
            )
            .is_null()
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(w) + i32::from(*status == 0)
        } else {
            0
        }
    }
}
// Fixed fold columns have no fold-update callback. Keep the pair local;
// automatic columns can reenter user code and must retain separate reads.
pub(crate) unsafe fn col_offsets(w: *mut c_void) -> (i32, i32) {
    unsafe {
        let fold = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::FOLDCOLUMN)
            .cast_const();
        if fold == b'a' {
            return (col_off(w), col_off2(w));
        }
        let status = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::STATUSCOLUMN);
        let number = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::NUMBER)
            != 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                != 0
            || *status != 0
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(w) + i32::from(*status == 0)
        } else {
            0
        };
        let first = number
            + i32::from(w == *crate::value::window::host::command_win())
            + (i32::from(fold) - i32::from(b'0'))
            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::SIGN_WIDTH)
                * 2;
        let continuation = if number != 0
            && !crate::text_unicode::reovim_text_strchr(
                *crate::startup::globals_retired::p_cpo
                    .get()
                    .cast_const()
                    .cast::<*mut u8>(),
                i32::from(b'n'),
            )
            .is_null()
        {
            number
        } else {
            0
        };
        (first, continuation)
    }
}
unsafe fn redraw_column(w: *mut c_void) {
    unsafe {
        if w == *crate::value::window::host::current_win()
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::CONCEAL)
                > 0
            && crate::upcalls_l6_screen::reovim_upcall_l6s_conceal_cursor_line(w)
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_winline(w, (*position(w)).line);
        }
        if *flags(w) & 4 != 0 {
            return;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::CURSORCOLUMN)
            != 0
        {
            redraw(w, 35);
        } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::CURSORLINE)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::CURSORLINE_FLAGS)
                & 2
                != 0
        {
            redraw(w, 10);
        }
        if *visual_active_ptr() && buffer(w) == *current_buf_ptr() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_buf_later(*current_buf_ptr(), 20);
        }
    }
}
unsafe fn redraw_line(w: *mut c_void) {
    unsafe {
        if *flags(w) & 16 != 0 {
            return;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::RELATIVENUMBER)
            != 0
            || crate::upcalls_l6_screen::reovim_upcall_l6s_win_cursorline_standout(w)
        {
            redraw(w, 10);
        }
    }
}
unsafe fn changed(w: *mut c_void) {
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::LINES_VALID) = 0;
        *flags(w) &= !(1 | 2 | 4 | 8 | 16 | 128 | 32 | 64);
        redraw(w, 40);
    }
}
pub(crate) unsafe fn check_moved(w: *mut c_void) {
    unsafe {
        let p = position(w);
        let old = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VALID_CURSOR);
        if (*p).line != (*old).line {
            *flags(w) &= !(1 | 2 | 4 | 8 | 16 | 128);
            if w == *crate::value::window::host::current_win()
                && (*old).line > 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::CONCEAL)
                    >= 2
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
                changed(w);
            }
            *old = *p;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID_LEFTCOL) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LEFTCOL);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID_SKIPCOL) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
        } else if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SKIPCOL)
            != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::VALID_SKIPCOL)
        {
            *flags(w) &= !(1 | 2 | 4 | 8 | 16 | 32 | 64);
            *old = *p;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID_LEFTCOL) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LEFTCOL);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID_SKIPCOL) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::SKIPCOL);
        } else if (*p).col != (*old).col
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LEFTCOL)
                != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VALID_LEFTCOL)
            || (*p).extra != (*old).extra
        {
            *flags(w) &= !(1 | 2 | 4);
            (*old).col = (*p).col;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VALID_LEFTCOL) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LEFTCOL);
            (*old).extra = (*p).extra;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
        }
    }
}
pub(crate) unsafe fn validate_vcol(w: *mut c_void) {
    unsafe {
        check_moved(w);
        if *flags(w) & 4 != 0 {
            return;
        }
        plines::vvcol(
            w,
            position(w),
            ptr::null_mut(),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
            ptr::null_mut(),
        );
        redraw_column(w);
        *flags(w) |= 4;
    }
}
unsafe fn validate_height(w: *mut c_void) {
    unsafe {
        check_moved(w);
        if *flags(w) & 8 != 0 {
            return;
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CLINE_HEIGHT) = plines::reovim_plines_win_full(
            w,
            (*position(w)).line,
            ptr::null_mut(),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::CLINE_FOLDED),
            true,
            true,
        );
        *flags(w) |= 8;
    }
}
unsafe fn anchored(w: *mut c_void) {
    unsafe { crate::value::window::reovim_win_check_anchored_floats(w) }
}
unsafe fn adjust_plines(w: *mut c_void) -> i32 {
    unsafe {
        let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::SKIPCOL);
        if skip == 0 {
            return 0;
        }
        let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            - col_off(w);
        let width2 = width + col_off2(w);
        if skip >= width && width2 > 0 {
            (skip - width) / width2 + 1
        } else {
            0
        }
    }
}
unsafe fn correct_topline(
    w: *mut c_void,
    n: i32,
    next: *mut i32,
    limit: bool,
    folded: *mut bool,
) -> i32 {
    unsafe {
        let mut rows = plines::reovim_plines_win_full(w, n, next, folded, true, false);
        if n == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE)
        {
            rows -= adjust_plines(w);
        }
        if limit {
            rows.min(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
            )
        } else {
            rows
        }
    }
}
unsafe fn empty_rows(w: *mut c_void, used: i32) {
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::FILLER_ROWS) = 0;
        if used == 0 {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::EMPTY_ROWS) = 0;
        } else {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::EMPTY_ROWS) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - used;
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::BOTLINE)
                <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                    .read(reovim_state::typed_refs::buf::LINES)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::FILLER_ROWS) =
                    plines::reovim_win_get_fill(
                        w,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::BOTLINE),
                    );
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::EMPTY_ROWS)
                    > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::FILLER_ROWS)
                {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::EMPTY_ROWS) -=
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::FILLER_ROWS);
                } else {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::FILLER_ROWS) =
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .read(reovim_state::typed_refs::win::EMPTY_ROWS);
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::EMPTY_ROWS) = 0;
                }
            }
        }
    }
}
unsafe fn botline(w: *mut c_void) {
    unsafe {
        check_moved(w);
        let (mut n, mut done) = if *flags(w) & 16 != 0 {
            (
                (*position(w)).line,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::CLINE_ROW),
            )
        } else {
            (
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE),
                0,
            )
        };
        while n
            <= reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                .read(reovim_state::typed_refs::buf::LINES)
        {
            let mut last = n;
            let mut folded = false;
            let rows = correct_topline(w, n, &mut last, true, &mut folded);
            if n <= (*position(w)).line && last >= (*position(w)).line {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_ROW) = done;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_HEIGHT) = rows;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_FOLDED) = folded;
                redraw_line(w);
                *flags(w) |= 16 | 8;
            }
            if done + rows
                > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            {
                break;
            }
            done += rows;
            n = last + 1;
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::BOTLINE) = n;
        *flags(w) |= 32 | 64;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
        empty_rows(w, done);
        anchored(w);
    }
}
unsafe fn reset_skip(w: *mut c_void) {
    unsafe {
        let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::SKIPCOL);
        if *skip != 0 {
            *skip = 0;
            redraw(w, 35);
        }
    }
}
unsafe fn marker(w: *mut c_void, mut extra: i32) -> i32 {
    unsafe {
        if extra == -1 {
            extra = col_off(w) - col_off2(w);
        }
        if *crate::options::reovim_get_showbreak_value(w) != 0 {
            return 0;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::LIST)
            != 0
            && load::<i32>(w, W_P_LCS_PREC) != 0
        {
            return 1;
        }
        if extra > 3 { 0 } else { 3 - extra }
    }
}
unsafe fn adjust_skip() {
    unsafe {
        let current = || *crate::value::window::host::current_win();
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::WRAP)
            == 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::SMOOTHSCROLL)
                == 0
            || (*position(current())).line
                != reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE)
        {
            return;
        }
        let width1 = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            - col_off(current());
        if width1 <= 0 {
            return;
        }
        let width2 = width1 + col_off2(current());
        let so = crate::options::reovim_get_scrolloff_value(current());
        let scroll = if so == 0 {
            0
        } else {
            i64::from(width1) + (so - 1) * i64::from(width2)
        };
        validate_height(current());
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::CLINE_HEIGHT)
            == reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            && plines::reovim_plines_win(current(), (*position(current())).line, false)
                <= reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
        {
            reset_skip(current());
            return;
        }
        validate_vcol(current());
        let overlap = marker(
            current(),
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - width2,
        );
        let mut scrolled = false;
        while reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
            .read(reovim_state::typed_refs::win::SKIPCOL)
            > 0
            && i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
            ) < i64::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::SKIPCOL)
                    + overlap,
            ) + scroll
        {
            let amount = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::SKIPCOL)
                >= width1 + width2
            {
                width2
            } else {
                width1
            };
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .field(reovim_state::typed_refs::win::SKIPCOL) -= amount;
            scrolled = true;
        }
        if scrolled {
            validate_vcol(current());
            redraw(current(), 40);
            return;
        }
        let mut row = 0;
        let mut col = i64::from(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIRTUAL_COLUMN),
        ) + scroll;
        if scroll > 0 {
            let mut size = plines::reovim_linetabsize_eol(
                current(),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::TOPLINE),
            );
            size = width1 + width2 * ((size - width1 + width2 - 1) / width2);
            while col > i64::from(size) {
                col -= i64::from(width2);
            }
        }
        col -= i64::from(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::SKIPCOL),
        );
        if col >= i64::from(width1) {
            col -= i64::from(width1);
            row += 1;
        }
        if col > i64::from(width2) {
            row += (col / i64::from(width2)) as i32;
        }
        if row
            >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
        {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                .read(reovim_state::typed_refs::win::SKIPCOL)
                == 0
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::SKIPCOL) += width1;
                row -= 1;
            }
            if row
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                    .field(reovim_state::typed_refs::win::SKIPCOL) += (row
                    - reovim_state::typed_refs::WindowRef::from_raw_unchecked(current())
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT))
                    * width2;
            }
            redraw(current(), 40);
        }
    }
}
unsafe fn cache(w: *mut c_void, index: i32) -> *mut crate::value::abi_types::WindowLine {
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::LINES)
            .cast::<crate::value::abi_types::WindowLine>()
            .add(index as usize)
    }
}
unsafe fn cursor_rows(w: *mut c_void) {
    unsafe {
        let invalid = !crate::upcalls_l6_screen::reovim_upcall_l6s_redrawing()
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LINES_VALID)
                == 0
            || (*cache(w, 0)).line
                > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::TOPLINE);
        let mut i = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .field(reovim_state::typed_refs::win::CLINE_ROW) = 0;
        let mut n = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
            .read(reovim_state::typed_refs::win::TOPLINE);
        while n < (*position(w)).line {
            let mut valid = false;
            if !invalid
                && i < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LINES_VALID)
            {
                if (*cache(w, i)).line < n || !(*cache(w, i)).valid {
                    i += 1;
                    continue;
                }
                if (*cache(w, i)).line == n {
                    if !reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                        .read(reovim_state::typed_refs::buf::MOD_SET)
                        || (*cache(w, i)).last_line < (*position(w)).line
                        || reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w))
                            .read(reovim_state::typed_refs::buf::MOD_TOP)
                            > (*cache(w, i)).last_line + 1
                    {
                        valid = true;
                    }
                } else if (*cache(w, i)).line > n {
                    i -= 1;
                }
            }
            if valid
                && (n
                    != reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::TOPLINE)
                    || (reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::SKIPCOL)
                        == 0
                        && !plines::reovim_win_may_fill(w)))
            {
                n = (*cache(w, i)).last_line + 1;
                if n > (*position(w)).line {
                    break;
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_ROW) +=
                    i32::from((*cache(w, i)).rows);
            } else {
                let mut last = n;
                let mut folded = false;
                let rows = correct_topline(w, n, &mut last, true, &mut folded);
                n = last + 1;
                if n + i32::from(
                    crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                        w,
                        n - 1,
                        false,
                    ),
                ) > (*position(w)).line
                {
                    break;
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_ROW) += rows;
            }
            i += 1;
        }
        check_moved(w);
        if *flags(w) & 8 == 0 {
            if invalid
                || i == reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LINES_VALID)
                || (i < reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::LINES_VALID)
                    && (!(*cache(w, i)).valid || (*cache(w, i)).line != (*position(w)).line))
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_HEIGHT) =
                    plines::reovim_plines_win_full(
                        w,
                        (*position(w)).line,
                        ptr::null_mut(),
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                            .field(reovim_state::typed_refs::win::CLINE_FOLDED),
                        true,
                        true,
                    );
            } else if i > reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .read(reovim_state::typed_refs::win::LINES_VALID)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_HEIGHT) = 0;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_FOLDED) =
                    crate::value::window::eval_retired::reovim_window_folding(
                        w,
                        (*position(w)).line,
                        ptr::null_mut(),
                        ptr::null_mut(),
                    );
            } else {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_HEIGHT) =
                    i32::from((*cache(w, i)).rows);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::CLINE_FOLDED) = (*cache(w, i)).folded;
            }
        }
        redraw_line(w);
        *flags(w) |= 16 | 8;
    }
}
viewport!(reovim_win_col_off,(w:*mut c_void)->i32,h,{col_off(w)});
viewport!(reovim_win_col_off2,(w:*mut c_void)->i32,h,{col_off2(w)});
viewport!(reovim_set_valid_virtcol,(w:*mut c_void,col:i32)->(),h,{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::VIRTUAL_COLUMN)=col;redraw_column(w);*flags(w)|=4;});
viewport!(reovim_update_curswant,()->(),h,{if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::SET_CURSWANT)!=0{reovim_update_curswant_force();}});
viewport!(reovim_update_curswant_force,()->(),h,{validate_vcol(*crate::value::window::host::current_win());*reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::CURSWANT)=reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::VIRTUAL_COLUMN);*reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::SET_CURSWANT)=0;});
viewport!(reovim_check_cursor_moved,(w:*mut c_void)->(),h,{check_moved(w)});
viewport!(reovim_changed_window_setting,(w:*mut c_void)->(),h,{changed(w)});
viewport!(reovim_changed_window_setting_all,()->(),h,{
 let mut tab=*crate::value::window::host::first_tab();while !tab.is_null(){let mut w=if tab==*crate::value::window::host::current_tab(){*crate::value::window::host::first_win()}else{reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab).read(reovim_state::typed_refs::tab::FIRST)};while !w.is_null(){changed(w);w=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::NEXT).cast();}tab=reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab).read(reovim_state::typed_refs::tab::NEXT).cast();}
});
viewport!(reovim_changed_cline_bef_curs,(w:*mut c_void)->(),h,{*flags(w)&=!(1|2|4|16|8|128);});
viewport!(reovim_changed_line_abv_curs,()->(),h,{*flags(*crate::value::window::host::current_win())&=!(1|2|4|16|8|128);});
viewport!(reovim_changed_line_abv_curs_win,(w:*mut c_void)->(),h,{*flags(w)&=!(1|2|4|16|8|128);});
viewport!(reovim_invalidate_botline_win,(w:*mut c_void)->(),h,{*flags(w)&=!(32|64);});
viewport!(reovim_approximate_botline_win,(w:*mut c_void)->(),h,{*flags(w)&=!32;});
viewport!(reovim_check_topfill,(w:*mut c_void,down:bool)->(),h,{
 if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::TOPFILL)>0{let rows=plines::reovim_plines_win_nofill(w,reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::TOPLINE),true);
 if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::TOPFILL)+rows>reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIEW_HEIGHT){if down&&reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::TOPLINE)>1{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::TOPLINE)-=1;*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::TOPFILL)=0;}else{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::TOPFILL)=(reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIEW_HEIGHT)-rows).max(0);}}}anchored(w);
});
viewport!(reovim_set_topline,(w:*mut c_void,n:i32)->(),h,{
 let previous=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::TOPLINE);let mut n=n;crate::value::window::eval_retired::reovim_window_folding(w,n,&mut n,ptr::null_mut());
 *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::BOTLINE)+=n-reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::TOPLINE);*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::BOTLINE)=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::BOTLINE).min(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer(w)).read(reovim_state::typed_refs::buf::LINES)+1);
 *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::TOPLINE)=n;*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::TOPLINE_WAS_SET)=1;if n!=previous{*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::TOPFILL)=0;}*flags(w)&=!(1|16|32|128);redraw(w,10);
});
viewport!(reovim_reset_skipcol,(w:*mut c_void)->(),h,{reset_skip(w)});
viewport!(reovim_scrolljump_value,(w:*mut c_void)->i32,_h,{if *scrolljump_ptr()>=0{*scrolljump_ptr() as i32}else{reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIEW_HEIGHT)*(-*scrolljump_ptr()) as i32/100}});
viewport!(reovim_sms_marker_overlap,(w:*mut c_void,extra:i32)->i32,h,{marker(w,extra)});
viewport!(reovim_skipcol_from_plines,(w:*mut c_void,offset:i32)->i32,h,{let width=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIEW_WIDTH)-col_off(w);(if offset>0{width}else{0})+(if offset>1{(width+col_off2(w))*(offset-1)}else{0})});
viewport!(reovim_adjust_skipcol,()->(),h,{adjust_skip()});
viewport!(reovim_validate_cursor_col,(w:*mut c_void)->(),h,{
 validate_vcol(w);if *flags(w)&2!=0{return;}let off=col_off(w);let mut col=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIRTUAL_COLUMN)+off;let width=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIEW_WIDTH)-off+col_off2(w);
 if reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::WRAP)!=0&&col>=reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIEW_WIDTH)&&width>0{col-=((col-reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::VIEW_WIDTH))/width+1)*width;}
 col=if col>reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::LEFTCOL){col-reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).read(reovim_state::typed_refs::win::LEFTCOL)}else{0};*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w).field(reovim_state::typed_refs::win::WCOL)=col;*flags(w)|=2;
});
viewport!(reovim_validate_virtcol,(w:*mut c_void)->(),h,{validate_vcol(w)});
viewport!(reovim_validate_cheight,(w:*mut c_void)->(),h,{validate_height(w)});
viewport!(reovim_validate_cursor,(w:*mut c_void)->(),h,{crate::cursor::reovim_check_cursor_lnum(w);check_moved(w);if *flags(w)&3!=3{scroll::reovim_curs_columns(w,1);}});
viewport!(reovim_validate_botline_win,(w:*mut c_void)->(),h,{if *flags(w)&32==0{botline(w);}});
viewport!(reovim_redraw_for_cursorcolumn,(w:*mut c_void)->(),h,{redraw_column(w)});
viewport!(reovim_redraw_for_cursorline,(w:*mut c_void)->(),h,{redraw_line(w)});
viewport!(reovim_curs_rows,(w:*mut c_void)->(),h,{cursor_rows(w)});
viewport!(reovim_comp_botline,(w:*mut c_void)->(),h,{botline(w)});
viewport!(reovim_adjust_plines_for_skipcol,(w:*mut c_void)->i32,h,{adjust_plines(w)});
viewport!(reovim_set_empty_rows,(w:*mut c_void,used:i32)->(),h,{empty_rows(w,used)});
viewport!(reovim_plines_correct_topline,(w:*mut c_void,n:i32,next:*mut i32,limit:bool,folded:*mut bool)->i32,h,{correct_topline(w,n,next,limit,folded)});
viewport!(reovim_cursor_valid,(w:*mut c_void)->i32,h,{check_moved(w);i32::from(*flags(w)&3==3)});

pub unsafe fn set_topline(w: *mut c_void, n: i32) {
    unsafe { reovim_set_topline(w, n) }
}

pub unsafe fn validate_cursor(w: *mut c_void) {
    unsafe { reovim_validate_cursor(w) }
}

pub unsafe fn win_col_off(w: *mut c_void) -> i32 {
    unsafe { reovim_win_col_off(w) }
}

pub mod retired;
