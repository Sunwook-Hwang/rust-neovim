//! Motions measured in visible screen rows and columns.
use super::*;
use crate::cursor::{mouse::control::Command, plines, viewport as vp};
use crate::input::{buffer::OperatorArguments, edit::motion};

pub(super) unsafe fn viewport(_h: &NormalHost) -> &vp::Host {
    &crate::cursor::viewport::retired::reovim_viewport_host
}

// Column just after the last displayed row, allowing for different margins on continuations.
fn row_end(length: i32, first: i32, continuation: i32) -> i32 {
    if length > first {
        ((length - first - 1) / continuation + 1) * continuation + first
    } else {
        first
    }
}

pub(super) unsafe fn nv_screengo(
    h: &NormalHost,
    oa: *mut OperatorArguments,
    dir: i32,
    dist: i32,
    skip: bool,
) -> bool {
    unsafe {
        let v = viewport(h);
        let w = *h.current_win();
        let pos = cursor(h);
        let want = field::<i32>(w, 148_usize);
        let virt = field::<i32>(w, crate::cursor::WIN_VIRTCOL);
        let width = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH);
        let first = width - vp::reovim_win_col_off(w, v);
        let cont = first + vp::reovim_win_col_off2(w, v);
        let cont = if cont == 0 { 1 } else { cont };
        let at_end = width != 0 && *want == MAXCOL;
        (*oa).motion = 0;
        (*oa).inclusive = *want == MAXCOL;
        let mut length = plines::reovim_linetabsize(w, (*pos).line, crate::cursor::hosts::plines());
        let mut success = true;
        let folded = |line| {
            crate::fold::reovim_fold_has(
                w,
                line,
                ptr::null_mut(),
                ptr::null_mut(),
                (&raw const crate::fold::retired::reovim_fold_query_host),
            )
        };
        if width != 0 {
            if at_end {
                vp::reovim_validate_virtcol(w, v);
                *want = if first <= 0 {
                    0
                } else if *virt >= first {
                    first - 1 + ((*virt - first) / cont + 1) * cont
                } else {
                    first - 1
                };
            } else {
                *want = (*want).min(row_end(length, first, cont) - 1);
            }
            for _ in 0..dist {
                if dir == BACKWARD {
                    if *want >= first && !folded((*pos).line) {
                        *want -= cont;
                    } else if (*pos).line <= 1 {
                        success = false;
                        break;
                    } else {
                        motion::reovim_cursor_up_inner(
                            w,
                            1,
                            skip,
                            (&raw const crate::input::edit::retired::reovim_insert_motion_host)
                                .cast(),
                        );
                        length = plines::reovim_linetabsize(
                            w,
                            (*pos).line,
                            crate::cursor::hosts::plines(),
                        );
                        *want += row_end(length, first, cont) - first;
                    }
                } else if *want + cont < row_end(length, first, cont) && !folded((*pos).line) {
                    *want += cont;
                } else if (*pos).line >= line_count(h) {
                    success = false;
                    break;
                } else {
                    motion::reovim_cursor_down_inner(
                        w,
                        1,
                        skip,
                        (&raw const crate::input::edit::retired::reovim_insert_motion_host).cast(),
                    );
                    *want %= cont;
                    if *want >= first {
                        *want -= cont;
                    }
                    length =
                        plines::reovim_linetabsize(w, (*pos).line, crate::cursor::hosts::plines());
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
        if (*pos).col > 0 && load::<i32>(w, crate::value::window::WIN_WRAP) != 0 {
            vp::reovim_validate_virtcol(w, v);
            let mut col = *virt;
            if col > first {
                let showbreak =
                    crate::options::reovim_get_showbreak_value(w, crate::host_tables::option());
                if *showbreak != 0 {
                    col -= crate::value::normal_mode::retired::vim_strsize(showbreak);
                }
            }
            let code = crate::utf8::reovim_utf_ptr2char(
                crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
            );
            if dir == FORWARD
                && col < *want
                && *want <= first
                && code > 255
                && !crate::unicode::reovim_isprint(
                    code,
                    crate::value::expression::text::retired::reovim_text_host.chartab(),
                )
            {
                crate::value::normal_mode::retired::callbacks::one_right();
            }
            if col > *want
                && (if *want < first {
                    *want > first / 2
                } else {
                    (*want - first) % cont > cont / 2
                })
            {
                (*pos).col -= 1;
            }
        }
        if at_end {
            *want = MAXCOL;
        }
        vp::reovim_adjust_skipcol(v);
        success
    }
}
export!(reovim_nv_screengo,nv_screengo,(oa:*mut OperatorArguments,dir:i32,dist:i32,skip:bool)->bool);

pub(super) unsafe fn nv_g_home_m_cmd(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let v = viewport(h);
        let w = *h.current_win();
        let oa = (*cap).operator;
        (*oa).motion = 0;
        (*oa).inclusive = false;
        let width = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH);
        let wrap = load::<i32>(w, crate::value::window::WIN_WRAP) != 0;
        let first = width - vp::reovim_win_col_off(w, v);
        let mut col;
        if wrap && width != 0 {
            let cont = first + vp::reovim_win_col_off2(w, v);
            vp::reovim_validate_virtcol(w, v);
            let virt = load::<i32>(w, crate::cursor::WIN_VIRTCOL);
            col = if virt >= first && cont > 0 {
                (virt - first) / cont * cont + first
            } else {
                0
            };
            let skip = load::<i32>(w, crate::value::window::WIN_SKIPCOL);
            if skip > 0 && (*cursor(h)).line == load::<i32>(w, crate::value::window::WIN_TOPLINE) {
                let overlap = vp::reovim_sms_marker_overlap(w, width - cont, v);
                if overlap > 0 && col == skip {
                    col += overlap;
                }
            }
        } else {
            col = load(w, crate::value::window::WIN_LEFTCOL);
        }
        if (*cap).next == i32::from(b'm') {
            col += (first
                + if wrap && col > 0 {
                    vp::reovim_win_col_off2(w, v)
                } else {
                    0
                })
                / 2;
        }
        crate::value::normal_mode::retired::callbacks::col_advance(col);
        if (*cap).next == i32::from(b'^') {
            while matches!(crate::value::normal_mode::retired::gchar_cursor(), 9 | 32)
                && crate::value::normal_mode::retired::callbacks::one_right()
            {}
            *field::<i32>(w, crate::cursor::viewport::W_VALID) &= !2;
        }
        set_curswant_later(h, true);
        if crate::fold::reovim_fold_any(
            w,
            (*crate::fold::retired::reovim_fold_query_host.control()).tree(),
        ) != 0
        {
            vp::reovim_validate_cheight(w, v);
            if load::<bool>(w, crate::cursor::viewport::W_CLINE_FOLDED) {
                vp::reovim_update_curswant_force(v);
            }
        }
        vp::reovim_adjust_skipcol(v);
    }
}
export!(reovim_nv_g_home_m_cmd,nv_g_home_m_cmd,(cap:*mut Command)->());

pub(super) unsafe fn nv_g_dollar_cmd(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let v = viewport(h);
        let w = *h.current_win();
        let oa = (*cap).operator;
        (*oa).motion = 0;
        (*oa).inclusive = true;
        let width = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH);
        let first = width - vp::reovim_win_col_off(w, v);
        let pos = cursor(h);
        let count = (*cap).count_one;
        if load::<i32>(w, crate::value::window::WIN_WRAP) != 0 && width != 0 {
            *field::<i32>(w, 148_usize) = MAXCOL;
            if count == 1 {
                let cont = first + vp::reovim_win_col_off2(w, v);
                vp::reovim_validate_virtcol(w, v);
                let virt = field::<i32>(w, crate::cursor::WIN_VIRTCOL);
                let mut col = first - 1;
                if *virt >= first && cont != 0 {
                    col += ((*virt - first) / cont + 1) * cont;
                }
                crate::value::normal_mode::retired::callbacks::col_advance(col);
                vp::reovim_update_curswant_force(v);
                if (*pos).col > 0 && *virt > col {
                    (*pos).col -= 1;
                }
            } else if !nv_screengo(h, oa, FORWARD, count - 1, false) {
                clearopbeep(h, oa.cast());
            }
        } else {
            if count > 1 {
                (crate::value::normal_mode::retired::callbacks::cursor_down_cb)(count - 1, false);
            }
            let end = load::<i32>(w, crate::value::window::WIN_LEFTCOL) + first;
            crate::value::normal_mode::retired::callbacks::col_advance(end - 1);
            if (*pos).col > 0
                && crate::value::normal_mode::retired::utf_ptr2cells(
                    crate::value::normal_mode::retired::get_cursor_pos_ptr().cast(),
                ) > 1
            {
                let mut col = 0;
                plines::reovim_getvvcol(
                    w,
                    pos,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut col,
                    crate::cursor::hosts::plines(),
                );
                if col >= load::<i32>(w, crate::value::window::WIN_LEFTCOL) + first {
                    (*pos).col -= 1;
                }
            }
            vp::reovim_update_curswant_force(v);
        }
        if (*cap).next == 4294953152_usize as i32 || (*cap).next == 4294953909_usize as i32 {
            while matches!(
                crate::value::normal_mode::retired::gchar_cursor(),
                0 | 9 | 32
            ) && crate::value::normal_mode::retired::callbacks::one_left()
            {}
            *field::<i32>(w, crate::cursor::viewport::W_VALID) &= !2;
        }
    }
}
export!(reovim_nv_g_dollar_cmd,nv_g_dollar_cmd,(cap:*mut Command)->());

unsafe fn nv_scroll(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let v = viewport(h);
        let w = *h.current_win();
        let oa = (*cap).operator;
        (*oa).motion = 1;
        crate::value::normal_mode::retired::setpcmark();
        let pos = cursor(h);
        let top = || load::<i32>(w, crate::value::window::WIN_TOPLINE);
        let bottom = || load::<i32>(w, crate::value::window::WIN_BOTLINE);
        let concealed = || crate::decoration_lifecycle::reovim_win_lines_concealed(w);
        let hidden = |row| {
            crate::decoration::reovim_decor_conceal_line(
                w,
                row,
                true,
                (&raw const crate::decoration_retired::reovim_decoration_host).cast(),
            )
        };
        let fold = |n, a, b| {
            crate::fold::reovim_fold_has(
                w,
                n,
                a,
                b,
                (&raw const crate::fold::retired::reovim_fold_query_host),
            )
        };
        let count = (*cap).count_one - 1;
        if (*cap).character == i32::from(b'L') {
            vp::reovim_validate_botline_win(w, v);
            (*pos).line = bottom() - 1;
            if count >= (*pos).line {
                (*pos).line = 1;
            } else if concealed() {
                let mut remaining = count;
                while remaining > 0 && (*pos).line > top() {
                    fold((*pos).line, &raw mut (*pos).line, ptr::null_mut());
                    remaining += i32::from(hidden((*pos).line)) - 1;
                    if (*pos).line > top() {
                        (*pos).line -= 1;
                    }
                }
            } else {
                (*pos).line -= count;
            }
        } else {
            let mut n = count;
            if (*cap).character == i32::from(b'M') {
                let height = load::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT);
                let mut used = load::<i32>(w, crate::value::window::WIN_TOPFILL)
                    - plines::reovim_win_get_fill(w, top(), crate::cursor::hosts::plines());
                vp::reovim_validate_botline_win(w, v);
                let half = (height - load::<i32>(w, crate::cursor::viewport::W_EMPTY_ROWS) + 1) / 2;
                n = 0;
                while top() + n < line_count(h) {
                    if n > 0
                        && used
                            + plines::reovim_win_get_fill(
                                w,
                                top() + n,
                                crate::cursor::hosts::plines(),
                            ) / 2
                            >= half
                    {
                        n -= 1;
                        break;
                    }
                    used += plines::reovim_plines_win(
                        w,
                        top() + n,
                        true,
                        crate::cursor::hosts::plines(),
                    );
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
            (*pos).line = (top() + n).min(line_count(h));
        }
        if (*oa).operation == OP_NOP {
            vp::scroll::reovim_cursor_correct(w, crate::cursor::hosts::scroll());
        }
        crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
    }
}
export!(reovim_nv_scroll,nv_scroll,(cap:*mut Command)->());
