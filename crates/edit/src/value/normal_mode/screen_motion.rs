//! Motions measured in visible screen rows and columns.
use super::*;
use crate::cursor::{mouse::control::Command, plines, viewport as vp};
use crate::input::{buffer::OperatorArguments, edit::motion};
use core::num::Wrapping;
use reovim_base::window_cursor::{current, set_cursor_line};
use reovim_state::typed_refs::win;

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
        let window = crate::cursor::curwin();
        let mut want = window.read(win::CURSWANT);
        let width = window.read(win::VIEW_WIDTH);
        let first = width - vp::col_off(window);
        let cont = first + vp::col_off2(window);
        let cont = if cont == 0 { 1 } else { cont };
        let at_end = width != 0 && want == MAXCOL;
        oa.motion = 0;
        oa.inclusive = want == MAXCOL;
        let mut length = plines::linetabsize(window, cursor().line);
        let mut success = true;
        let folded = |line| crate::fold::has_folding(window, line, None, None);
        if width != 0 {
            if at_end {
                vp::validate_vcol(window);
                let virt = window.read(win::VIRTUAL_COLUMN);
                want = if first <= 0 {
                    0
                } else if virt >= first {
                    first - 1 + ((virt - first) / cont + 1) * cont
                } else {
                    first - 1
                };
            } else {
                want = want.min(row_end(length, first, cont).wrapping_sub(1));
            }
            for _ in 0..dist {
                if dir == BACKWARD {
                    if want >= first && !folded(cursor().line) {
                        want = want.wrapping_sub(cont);
                    } else if cursor().line <= 1 {
                        success = false;
                        break;
                    } else {
                        set_cursor_line(motion::line_above(current(), cursor().line, 1, skip));
                        length = plines::linetabsize(window, cursor().line);
                        let last_row = row_end(length, first, cont).wrapping_sub(first);
                        want = want.wrapping_add(last_row);
                    }
                } else if want.wrapping_add(cont) < row_end(length, first, cont)
                    && !folded(cursor().line)
                {
                    want = want.wrapping_add(cont);
                } else if cursor().line >= line_count() {
                    success = false;
                    break;
                } else {
                    set_cursor_line(motion::line_below(current(), cursor().line, 1, skip));
                    want = want.wrapping_rem(cont);
                    if want >= first {
                        want = want.wrapping_sub(cont);
                    }
                    length = plines::linetabsize(window, cursor().line);
                }
            }
        }
        crate::cursor::win_write(window, win::CURSWANT, want);
        crate::value::normal_mode::retired::callbacks::col_advance(
            if crate::value::normal_mode::retired::callbacks::virtual_is_active() && at_end {
                MAXCOL
            } else {
                want
            },
        );
        if cursor().col > 0 && window.read(win::WRAP) != 0 {
            vp::validate_vcol(window);
            let mut col = window.read(win::VIRTUAL_COLUMN);
            if col > first {
                col = col
                    .wrapping_sub(reovim_base::option_values::with_showbreak(window, |text| {
                        crate::value::expression::text::strsize(text)
                    }));
            }
            let code = crate::utf8::reovim_utf_ptr2char(
                crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
            );
            if dir == FORWARD
                && col < want
                && want <= first
                && code > 255
                && !crate::unicode::reovim_isprint(code, crate::value::expression::text::chartab())
            {
                crate::value::normal_mode::retired::callbacks::one_right();
            }
            if col > want
                && (if want < first {
                    want > first / 2
                } else {
                    want.wrapping_sub(first).wrapping_rem(cont) > cont / 2
                })
            {
                update_cursor(|pos| pos.col -= 1);
            }
        }
        if at_end {
            crate::cursor::win_write(window, win::CURSWANT, MAXCOL);
        }
        vp::reovim_adjust_skipcol();
        success
    }
}
pub(super) use reovim_nv_screengo as nv_screengo;

pub fn reovim_nv_g_home_m_cmd(cap: &mut Command) {
    let window = crate::cursor::curwin();
    cap.operator.motion = 0;
    cap.operator.inclusive = false;
    let width = window.read(win::VIEW_WIDTH);
    let wrap = window.read(win::WRAP) != 0;
    let first = width - vp::col_off(window);
    let mut col;
    if wrap && width != 0 {
        let cont = first + vp::col_off2(window);
        vp::validate_vcol(window);
        let virt = window.read(win::VIRTUAL_COLUMN);
        col = if virt >= first && cont > 0 {
            (virt - first) / cont * cont + first
        } else {
            0
        };
        let skip = window.read(win::SKIPCOL);
        if skip > 0 && cursor().line == window.read(win::TOPLINE) {
            let overlap = vp::sms_marker_overlap(window, width - cont);
            if overlap > 0 && col == skip {
                col += overlap;
            }
        }
    } else {
        col = window.read(win::LEFTCOL);
    }
    if cap.next == i32::from(b'm') {
        col += (first
            + if wrap && col > 0 {
                vp::col_off2(window)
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
        crate::cursor::win_write(
            window,
            win::VALID,
            window.read(win::VALID) & !crate::cursor::VALID_WCOL,
        );
    }
    set_curswant_later(true);
    if crate::fold::any_folding(window) {
        vp::validate_height(window);
        if window.read(win::CLINE_FOLDED) {
            vp::reovim_update_curswant_force();
        }
    }
    vp::reovim_adjust_skipcol();
}
pub(super) use reovim_nv_g_home_m_cmd as nv_g_home_m_cmd;

pub(super) fn nv_g_dollar_cmd(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `curwin`/cursor globals are initialized.
    unsafe {
        let window = crate::cursor::curwin();
        let oa = &mut cap.operator;
        oa.motion = 0;
        oa.inclusive = true;
        let width = window.read(win::VIEW_WIDTH);
        let first = width - vp::col_off(window);
        let count = cap.count_one;
        if window.read(win::WRAP) != 0 && width != 0 {
            crate::cursor::win_write(window, win::CURSWANT, MAXCOL);
            if count == 1 {
                let cont = first + vp::col_off2(window);
                vp::validate_vcol(window);
                let virt = window.read(win::VIRTUAL_COLUMN);
                let mut col = first - 1;
                if virt >= first && cont != 0 {
                    let rows = virt.wrapping_sub(first).wrapping_div(cont);
                    col = col.wrapping_add(rows.wrapping_add(1).wrapping_mul(cont));
                }
                crate::value::normal_mode::retired::callbacks::col_advance(col);
                vp::reovim_update_curswant_force();
                if cursor().col > 0 && window.read(win::VIRTUAL_COLUMN) > col {
                    update_cursor(|pos| pos.col -= 1);
                }
            } else if !nv_screengo(oa, FORWARD, count - 1, false) {
                clearopbeep(oa);
            }
        } else {
            if count > 1 {
                (crate::value::normal_mode::retired::callbacks::cursor_down_cb)(count - 1, false);
            }
            let end = window.read(win::LEFTCOL) + first;
            crate::value::normal_mode::retired::callbacks::col_advance(end - 1);
            if cursor().col > 0
                && crate::value::normal_mode::retired::utf_ptr2cells(
                    crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
                ) > 1
            {
                let mut col = 0;
                plines::vvcol(window, &mut cursor(), None, None, Some(&mut col));
                if col >= window.read(win::LEFTCOL) + first {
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
            crate::cursor::win_write(
                window,
                win::VALID,
                window.read(win::VALID) & !crate::cursor::VALID_WCOL,
            );
        }
    }
}

pub fn reovim_nv_scroll(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `curwin`/cursor globals are initialized.
    unsafe {
        let window = crate::cursor::curwin();
        cap.operator.motion = 1;
        crate::value::normal_mode::retired::setpcmark();
        let top = || window.read(win::TOPLINE);
        let bottom = || window.read(win::BOTLINE);
        let concealed = || reovim_display::decoration_lifecycle::lines_concealed(current());
        let hidden = |row| {
            crate::upcalls_l4_display::reovim_upcall_l4d_decor_conceal_line(
                window.as_ptr(),
                row,
                true,
            )
        };
        let count = cap.count_one - 1;
        if cap.character == i32::from(b'L') {
            vp::validate_botline_win(window);
            set_cursor_line(bottom() - 1);
            if count >= cursor().line {
                set_cursor_line(1);
            } else if concealed() {
                let mut remaining = count;
                while remaining > 0 && cursor().line > top() {
                    let mut line = cursor().line;
                    crate::fold::has_folding(window, line, Some(&mut line), None);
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
                let height = window.read(win::VIEW_HEIGHT);
                let mut used = window.read(win::TOPFILL) - plines::fill(window, top());
                vp::validate_botline_win(window);
                let half = (height - window.read(win::EMPTY_ROWS) + 1) / 2;
                n = 0;
                while top() + n < line_count() {
                    if n > 0 && used + plines::fill(window, top() + n) / 2 >= half {
                        n -= 1;
                        break;
                    }
                    used += plines::plines_win(window, top() + n, true);
                    if used >= half {
                        break;
                    }
                    let mut last = 0;
                    if crate::fold::has_folding(window, top() + n, None, Some(&mut last)) {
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
                    crate::fold::has_folding(window, line, None, Some(&mut line));
                    line += 1;
                }
                n = line - top();
            }
            set_cursor_line((top() + n).min(line_count()));
        }
        if cap.operator.operation == OP_NOP {
            vp::scroll::cursor_correct(window);
        }
        crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
    }
}
