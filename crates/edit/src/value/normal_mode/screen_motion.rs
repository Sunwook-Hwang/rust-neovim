//! Motions measured in visible screen rows and columns.
use super::*;
use crate::cursor::{mouse::control::Command, plines, viewport as vp};
use crate::input::{buffer::OperatorArguments, edit::motion};
use core::num::Wrapping;
use reovim_base::window_cursor::{current, set_cursor_line};

// Column just after the last displayed row, allowing for different margins on continuations.
// The margins can leave no text columns (`first <= 0`, `continuation < 0`) while the line is
// MAXCOL cells long: the columns wrap around then, as in nvim.
fn row_end(length: i32, first: i32, continuation: i32) -> i32 {
    let (length, first, continuation) = (Wrapping(length), Wrapping(first), Wrapping(continuation));
    let end = if length > first {
        ((length - first - Wrapping(1)) / continuation + Wrapping(1)) * continuation + first
    } else {
        first
    };
    end.0
}

pub fn reovim_nv_screengo(oa: &mut OperatorArguments, dir: i32, dist: i32, skip: bool) -> bool {
    // SAFETY: Single-threaded editor runtime; `curwin`, cursor, fold, and option globals are live.
    unsafe {
        let win = crate::cursor::curwin();
        let w = win.as_ptr();
        let want = win.field_ptr(reovim_state::typed_refs::win::CURSWANT);
        let virt = win.field_ptr(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
        let width = win.read(reovim_state::typed_refs::win::VIEW_WIDTH);
        let first = width - vp::reovim_win_col_off(w);
        let cont = first + vp::reovim_win_col_off2(w);
        let cont = if cont == 0 { 1 } else { cont };
        let at_end = width != 0 && *want == MAXCOL;
        oa.motion = 0;
        oa.inclusive = *want == MAXCOL;
        let mut length = plines::linetabsize(win, cursor().line);
        let mut success = true;
        let folded = |line| crate::fold::reovim_fold_has(w, line, ptr::null_mut(), ptr::null_mut());
        if width != 0 {
            if at_end {
                vp::reovim_validate_virtcol(w);
                *want = if first <= 0 {
                    0
                } else if *virt >= first {
                    first - 1 + ((*virt - first) / cont + 1) * cont
                } else {
                    first - 1
                };
            } else {
                *want = (*want).min(row_end(length, first, cont).wrapping_sub(1));
            }
            for _ in 0..dist {
                if dir == BACKWARD {
                    if *want >= first && !folded(cursor().line) {
                        *want = want.read().wrapping_sub(cont);
                    } else if cursor().line <= 1 {
                        success = false;
                        break;
                    } else {
                        set_cursor_line(motion::line_above(current(), cursor().line, 1, skip));
                        length = plines::linetabsize(win, cursor().line);
                        let last_row = row_end(length, first, cont).wrapping_sub(first);
                        *want = want.read().wrapping_add(last_row);
                    }
                } else if want.read().wrapping_add(cont) < row_end(length, first, cont)
                    && !folded(cursor().line)
                {
                    *want = want.read().wrapping_add(cont);
                } else if cursor().line >= line_count() {
                    success = false;
                    break;
                } else {
                    set_cursor_line(motion::line_below(current(), cursor().line, 1, skip));
                    *want = want.read().wrapping_rem(cont);
                    if *want >= first {
                        *want = want.read().wrapping_sub(cont);
                    }
                    length = plines::linetabsize(win, cursor().line);
                }
            }
        }
        crate::value::normal_mode::retired::callbacks::col_advance(
            if crate::value::normal_mode::retired::callbacks::virtual_is_active() && at_end {
                MAXCOL
            } else {
                *want
            },
        );
        if cursor().col > 0 && win.read(reovim_state::typed_refs::win::WRAP) != 0 {
            vp::reovim_validate_virtcol(w);
            let mut col = *virt;
            if col > first {
                let live = win;
                col = col.wrapping_sub(reovim_base::option_values::with_showbreak(live, |text| {
                    crate::value::expression::text::strsize(text)
                }));
            }
            let code = crate::utf8::reovim_utf_ptr2char(
                crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
            );
            if dir == FORWARD
                && col < *want
                && *want <= first
                && code > 255
                && !crate::unicode::reovim_isprint(code, crate::value::expression::text::chartab())
            {
                crate::value::normal_mode::retired::callbacks::one_right();
            }
            if col > *want
                && (if *want < first {
                    *want > first / 2
                } else {
                    want.read().wrapping_sub(first).wrapping_rem(cont) > cont / 2
                })
            {
                update_cursor(|pos| pos.col -= 1);
            }
        }
        if at_end {
            *want = MAXCOL;
        }
        vp::reovim_adjust_skipcol();
        success
    }
}
pub(super) use reovim_nv_screengo as nv_screengo;

pub fn reovim_nv_g_home_m_cmd(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `curwin`/cursor globals are initialized.
    unsafe {
        let win = crate::cursor::curwin();
        let w = win.as_ptr();
        cap.operator.motion = 0;
        cap.operator.inclusive = false;
        let width = win.read(reovim_state::typed_refs::win::VIEW_WIDTH);
        let wrap = win.read(reovim_state::typed_refs::win::WRAP) != 0;
        let first = width - vp::reovim_win_col_off(w);
        let mut col;
        if wrap && width != 0 {
            let cont = first + vp::reovim_win_col_off2(w);
            vp::reovim_validate_virtcol(w);
            let virt = win.read(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
            col = if virt >= first && cont > 0 {
                (virt - first) / cont * cont + first
            } else {
                0
            };
            let skip = win.read(reovim_state::typed_refs::win::SKIPCOL);
            if skip > 0 && cursor().line == win.read(reovim_state::typed_refs::win::TOPLINE) {
                let overlap = vp::reovim_sms_marker_overlap(w, width - cont);
                if overlap > 0 && col == skip {
                    col += overlap;
                }
            }
        } else {
            col = win.read(reovim_state::typed_refs::win::LEFTCOL);
        }
        if cap.next == i32::from(b'm') {
            col += (first
                + if wrap && col > 0 {
                    vp::reovim_win_col_off2(w)
                } else {
                    0
                })
                / 2;
        }
        crate::value::normal_mode::retired::callbacks::col_advance(col);
        if cap.next == i32::from(b'^') {
            while matches!(crate::value::normal_mode::retired::gchar_cursor(), 9 | 32)
                && crate::value::normal_mode::retired::callbacks::one_right()
            {}
            *win.field_ptr(reovim_state::typed_refs::win::VALID) &= !crate::cursor::VALID_WCOL;
        }
        set_curswant_later(true);
        if crate::fold::reovim_fold_any(w) != 0 {
            vp::reovim_validate_cheight(w);
            if win.read(reovim_state::typed_refs::win::CLINE_FOLDED) {
                vp::reovim_update_curswant_force();
            }
        }
        vp::reovim_adjust_skipcol();
    }
}
pub(super) use reovim_nv_g_home_m_cmd as nv_g_home_m_cmd;

pub(super) fn nv_g_dollar_cmd(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `curwin`/cursor globals are initialized.
    unsafe {
        let win = crate::cursor::curwin();
        let w = win.as_ptr();
        let oa = &mut cap.operator;
        oa.motion = 0;
        oa.inclusive = true;
        let width = win.read(reovim_state::typed_refs::win::VIEW_WIDTH);
        let first = width - vp::reovim_win_col_off(w);
        let count = cap.count_one;
        if win.read(reovim_state::typed_refs::win::WRAP) != 0 && width != 0 {
            crate::cursor::win_write(win, reovim_state::typed_refs::win::CURSWANT, MAXCOL);
            if count == 1 {
                let cont = first + vp::reovim_win_col_off2(w);
                vp::reovim_validate_virtcol(w);
                let virt = win.field_ptr(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
                let mut col = first - 1;
                if *virt >= first && cont != 0 {
                    let rows = virt.read().wrapping_sub(first).wrapping_div(cont);
                    col = col.wrapping_add(rows.wrapping_add(1).wrapping_mul(cont));
                }
                crate::value::normal_mode::retired::callbacks::col_advance(col);
                vp::reovim_update_curswant_force();
                if cursor().col > 0 && *virt > col {
                    update_cursor(|pos| pos.col -= 1);
                }
            } else if !nv_screengo(oa, FORWARD, count - 1, false) {
                clearopbeep(oa);
            }
        } else {
            if count > 1 {
                (crate::value::normal_mode::retired::callbacks::cursor_down_cb)(count - 1, false);
            }
            let end = win.read(reovim_state::typed_refs::win::LEFTCOL) + first;
            crate::value::normal_mode::retired::callbacks::col_advance(end - 1);
            if cursor().col > 0
                && crate::value::normal_mode::retired::utf_ptr2cells(
                    crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
                ) > 1
            {
                let mut col = 0;
                plines::vvcol(win, &mut cursor(), None, None, Some(&mut col));
                if col >= win.read(reovim_state::typed_refs::win::LEFTCOL) + first {
                    update_cursor(|pos| pos.col -= 1);
                }
            }
            vp::reovim_update_curswant_force();
        }
        if cap.next == 4294953152_usize as i32 || cap.next == 4294953909_usize as i32 {
            while matches!(
                crate::value::normal_mode::retired::gchar_cursor(),
                0 | 9 | 32
            ) && crate::value::normal_mode::retired::callbacks::one_left()
            {}
            *win.field_ptr(reovim_state::typed_refs::win::VALID) &= !crate::cursor::VALID_WCOL;
        }
    }
}

pub fn reovim_nv_scroll(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `curwin`/cursor globals are initialized.
    unsafe {
        let win = crate::cursor::curwin();
        let w = win.as_ptr();
        cap.operator.motion = 1;
        crate::value::normal_mode::retired::setpcmark();
        let top = || win.read(reovim_state::typed_refs::win::TOPLINE);
        let bottom = || win.read(reovim_state::typed_refs::win::BOTLINE);
        let concealed = || reovim_display::decoration_lifecycle::lines_concealed(current());
        let hidden =
            |row| crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(w, row, true);
        let fold = |n, a, b| crate::fold::reovim_fold_has(w, n, a, b);
        let count = cap.count_one - 1;
        if cap.character == i32::from(b'L') {
            vp::reovim_validate_botline_win(w);
            set_cursor_line(bottom() - 1);
            if count >= cursor().line {
                set_cursor_line(1);
            } else if concealed() {
                let mut remaining = count;
                while remaining > 0 && cursor().line > top() {
                    let mut line = cursor().line;
                    fold(line, &raw mut line, ptr::null_mut());
                    set_cursor_line(line);
                    remaining += i32::from(hidden(cursor().line)) - 1;
                    if cursor().line > top() {
                        update_cursor(|pos| pos.line -= 1);
                    }
                }
            } else {
                update_cursor(|pos| pos.line -= count);
            }
        } else {
            let mut n = count;
            if cap.character == i32::from(b'M') {
                let height = win.read(reovim_state::typed_refs::win::VIEW_HEIGHT);
                let mut used =
                    win.read(reovim_state::typed_refs::win::TOPFILL) - plines::fill(win, top());
                vp::reovim_validate_botline_win(w);
                let half = (height - win.read(reovim_state::typed_refs::win::EMPTY_ROWS) + 1) / 2;
                n = 0;
                while top() + n < line_count() {
                    if n > 0 && used + plines::fill(win, top() + n) / 2 >= half {
                        n -= 1;
                        break;
                    }
                    used += plines::plines_win(win, top() + n, true);
                    if used >= half {
                        break;
                    }
                    let mut last = 0;
                    if fold(top() + n, ptr::null_mut(), &mut last) {
                        n = last - top();
                    }
                    n += 1;
                }
                if n > 0 && used > height {
                    n -= 1;
                }
            } else if concealed() {
                let mut line = top();
                while (hidden(line - 1) || {
                    let old = n;
                    n -= 1;
                    old > 0
                }) && line < bottom() - 1
                {
                    fold(line, ptr::null_mut(), &mut line);
                    line += 1;
                }
                n = line - top();
            }
            set_cursor_line((top() + n).min(line_count()));
        }
        if cap.operator.operation == OP_NOP {
            vp::scroll::reovim_cursor_correct(w);
        }
        crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
    }
}
