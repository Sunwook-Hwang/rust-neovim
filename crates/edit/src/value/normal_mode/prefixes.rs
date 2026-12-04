//! Dispatch Normal g and z commands against live windows and operator state.
use super::*;
use crate::{
    cursor::{mouse::control::Command, plines, viewport},
    fold,
};

pub(super) unsafe fn nv_g_cmd(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let oa = (*cap).operator;
        let raw = cap.cast();
        let m = &*h.messages();
        let _v = screen_motion::viewport(h);
        let w = &*crate::host_tables::window();
        let key = (*cap).next;
        // Normalize only for dispatch. Helpers still see the original keypad key.
        let dispatch = if key == *h.keys().add(K_BS) {
            (*cap).next = 8;
            8
        } else if key == *h.keys().add(K_UP) {
            i32::from(b'k')
        } else if key == *h.keys().add(K_DOWN) {
            i32::from(b'j')
        } else if key == *h.keys().add(K_HOME) || key == super::KEYPAD_HOME as i32 {
            i32::from(b'0')
        } else if key == *h.keys().add(K_END) || key == 4294953909_usize as i32 {
            i32::from(b'$')
        } else {
            key
        };
        let k = u8::try_from(dispatch).ok();
        match k {
            Some(1 | 24) => {
                if *h.visual_active() {
                    (*cap).argument = 1;
                    (*cap).character = key;
                    (*cap).next = 0;
                    nv_addsub(h, raw);
                } else {
                    clearopbeep(h, oa.cast());
                }
            }
            Some(b'R') => {
                (*cap).argument = 1;
                nv_replace_mode(h, raw);
            }
            Some(b'r') => nv_vreplace(h, raw),
            Some(b'&') => {
                crate::value::normal_mode::retired::do_cmdline_cmd(c"%s//~/&".as_ptr().cast());
            }
            Some(b'v') => nv_gv_cmd(h, raw),
            Some(b'V') => *h.visual_reselect() = 0,
            Some(b'h' | b'H' | 8) => {
                (*cap).character = (*cap).next + i32::from(b'v' - b'h');
                (*cap).argument = 1;
                visual_commands::nv_visual(h, cap);
            }
            Some(b'n' | b'N') => {
                if crate::search::patterns::reovim_current_search(
                    (*cap).count_one,
                    key == i32::from(b'n'),
                    &raw const crate::search::patterns::retired::reovim_search_host,
                ) == 0
                {
                    clearopbeep(h, oa.cast());
                }
            }
            Some(b'j' | b'k') => {
                let down = k == Some(b'j');
                let moved = if load::<i32>(*h.current_win(), crate::value::window::WIN_WRAP) != 0 {
                    screen_motion::nv_screengo(
                        h,
                        oa,
                        if down { FORWARD } else { BACKWARD },
                        (*cap).count_one,
                        false,
                    )
                } else {
                    (*oa).motion = MT_LINE_WISE;
                    let step = if down {
                        crate::value::normal_mode::retired::callbacks::cursor_down_cb
                    } else {
                        crate::value::normal_mode::retired::callbacks::cursor_up_cb
                    };
                    step((*cap).count_one, (*oa).operation == OP_NOP)
                };
                if !moved {
                    clearopbeep(h, oa.cast());
                }
            }
            Some(b'J') => nv_join(h, raw),
            Some(b'^' | b'0' | b'm') => screen_motion::nv_g_home_m_cmd(h, cap),
            Some(b'M') => {
                (*oa).motion = MT_CHAR_WISE;
                (*oa).inclusive = false;
                let length = plines::reovim_linetabsize(
                    *h.current_win(),
                    (*cursor(h)).line,
                    crate::cursor::hosts::plines(),
                );
                let count = (*cap).count;
                crate::value::normal_mode::retired::callbacks::col_advance(
                    if (1..=100).contains(&count) {
                        length.wrapping_mul(count) / 100
                    } else {
                        length / 2
                    },
                );
                set_curswant_later(h, true);
            }
            Some(b'_') => nv_g_underscore_cmd(h, raw),
            Some(b'$') => screen_motion::nv_g_dollar_cmd(h, cap),
            Some(b'*' | b'#' | 0xa3 | 29 | b']') => ident::nv_ident(h, cap),
            Some(b'e' | b'E') => {
                (*oa).motion = MT_CHAR_WISE;
                set_curswant_later(h, true);
                (*oa).inclusive = true;
                if crate::value::textobject::reovim_bckend_word(
                    (*cap).count_one,
                    key == i32::from(b'E'),
                    false,
                ) == 0
                {
                    clearopbeep(h, oa.cast());
                }
            }
            Some(7) => crate::value::operators::reovim_cursor_pos_info(ptr::null_mut(), h.ops()),
            Some(b'i') => nv_gi_cmd(h, raw),
            Some(b'I') => {
                crate::value::normal_mode::retired::beginline(0);
                if !checkclearopq(h, oa.cast()) {
                    invoke_edit(h, raw, 0, i32::from(b'g'), 0);
                }
            }
            Some(b'f' | b'F') => ex_commands::nv_gotofile(h, cap),
            Some(b'\'' | b'`') => {
                if k == Some(b'\'') {
                    (*cap).argument = 1;
                }
                nv_gomark(h, raw);
            }
            Some(b's') => crate::command::lifecycle::reovim_cmd_sleep(
                i64::from((*cap).count_one.wrapping_mul(1000)),
                false,
                &raw const crate::command::ex_docmd_retired::reovim_quit_host,
            ),
            Some(b'a') => crate::value::normal_mode::retired::callbacks::ascii_info(),
            Some(b'8') => {
                if (*cap).count == 8 {
                    crate::value::mbyte::reovim_utf_find_illegal(m.mbyte());
                } else {
                    crate::value::mbyte::reovim_show_utf8(m.mbyte());
                }
            }
            Some(b'<') => crate::message::reovim_show_sb_text(m),
            Some(b'g') => {
                (*cap).argument = 0;
                nv_goto(h, raw);
            }
            Some(b'q' | b'w' | b'~' | b'u' | b'U' | b'?' | b'@') => {
                if matches!(k, Some(b'q' | b'w')) {
                    (*oa).cursor_start = *cursor(h);
                }
                nv_operator(h, raw);
            }
            Some(b'd' | b'D') => ident::nv_gd(h, oa, key, (*cap).count),
            Some(b'p' | b'P') => nv_put(h, raw),
            Some(b'o') => {
                (*oa).inclusive = false;
                crate::value::normal_mode::retired::goto_byte((*cap).count);
            }
            Some(b'Q') => {
                if !state::check_text_locked(h, oa.cast()) && !checkclearopq(h, oa.cast()) {
                    crate::value::normal_mode::retired::do_exmode();
                }
            }
            Some(b',' | b';') => {
                if k == Some(b';') {
                    (*cap).count_one = -(*cap).count_one;
                }
                nv_pcmark(h, raw);
            }
            Some(b't' | b'T') => {
                if !checkclearop(h, oa.cast()) {
                    crate::value::normal_mode::retired::goto_tabpage(if k == Some(b't') {
                        (*cap).count
                    } else {
                        -(*cap).count_one
                    });
                }
            }
            Some(9) => {
                if !checkclearop(h, oa.cast())
                    && !crate::value::window::reovim_goto_tabpage_lastused(w)
                {
                    clearopbeep(h, oa.cast());
                }
            }
            Some(b'+' | b'-') => {
                if !checkclearopq(h, oa.cast()) {
                    crate::value::normal_mode::retired::callbacks::undo_timeline(
                        if k == Some(b'-') {
                            -(*cap).count_one
                        } else {
                            (*cap).count_one
                        },
                    );
                }
            }
            _ if key == *h.keys().add(K_IGNORE) => {}
            _ => {
                // showcmd's mouse list also includes four wheel keys, which g does not handle.
                let ignored = core::slice::from_raw_parts(h.showcmd_ignored(), 22);
                if ignored[1..11].contains(&key) || ignored[15..21].contains(&key) {
                    *h.mod_mask() = MOD_MASK_CTRL;
                    crate::cursor::mouse::click::reovim_do_mouse(
                        oa,
                        key,
                        BACKWARD,
                        (*cap).count_one,
                        false,
                        h.mouse_click(),
                    );
                } else {
                    clearopbeep(h, oa.cast());
                }
            }
        }
    }
}
export!(reovim_nv_g_cmd,nv_g_cmd,(cap:*mut Command)->());

unsafe fn nv_zet(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let oa = (*cap).operator;
        let v = screen_motion::viewport(h);
        let w = &*crate::host_tables::window();
        let q = &crate::fold::retired::reovim_fold_query_host;
        let control = &*q.control();
        let tree = &*control.tree();
        let old_enabled = load::<i32>(*h.current_win(), tree.enabled());
        let mut old_level = i64::from(load::<i64>(*h.current_win(), control.foldlevel()) as i32);
        let siso = crate::options::lifecycle::reovim_get_sidescrolloff_value(*h.current_win());
        let mut code = (*cap).next;
        if (48..=57).contains(&code) && !ex_commands::nv_z_get_count(h, cap, &mut code) {
            return;
        }
        let original = u8::try_from((*cap).next).ok();
        if !matches!(original, Some(b'f' | b'F' | b'j' | b'k'))
            && !(*h.visual_active() && matches!(original, Some(b'd' | b'c' | b'C' | b'o' | b'O')))
            && checkclearop(h, oa.cast())
        {
            return;
        }
        let key = u8::try_from(code).ok();
        if matches!(
            key,
            Some(b'+' | 13 | 10 | b't' | b'.' | b'z' | b'^' | b'-' | b'b')
        ) && (*cap).count != 0
            && (*cap).count != (*cursor(h)).line
        {
            crate::value::normal_mode::retired::setpcmark();
            (*cursor(h)).line = (*cap).count.min(line_count(h));
            crate::value::normal_mode::retired::callbacks::check_col();
        }
        let win = || *h.current_win();
        let pos = || *cursor(h);
        let enabled = || field::<i32>(win(), tree.enabled());
        let level = || field::<i64>(win(), control.foldlevel());
        let folded = || {
            crate::value::window::eval_retired::reovim_window_folding(
                win(),
                pos().line,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        let count = (*cap).count_one;
        let dispatch = if code == super::KEYPAD_ENTER as i32 {
            Some(13)
        } else if code == *h.keys().add(K_LEFT) {
            Some(b'h')
        } else if code == *h.keys().add(K_RIGHT) {
            Some(b'l')
        } else {
            key
        };
        match dispatch {
            Some(b'+' | 10 | 13 | b't' | b'.' | b'z' | b'^' | b'-' | b'b') => {
                if key == Some(b'+') && (*cap).count == 0 {
                    viewport::reovim_validate_botline_win(win(), v);
                    (*cursor(h)).line =
                        load::<i32>(win(), crate::value::window::WIN_BOTLINE).min(line_count(h));
                } else if key == Some(b'^') {
                    if (*cap).count != 0 {
                        viewport::scroll::reovim_scroll_cursor_bot(
                            win(),
                            0,
                            true,
                            crate::cursor::hosts::scroll(),
                        );
                        (*cursor(h)).line = load(win(), crate::value::window::WIN_TOPLINE);
                    } else {
                        (*cursor(h)).line =
                            (load::<i32>(win(), crate::value::window::WIN_TOPLINE) - 1).max(1);
                    }
                }
                if !matches!(dispatch, Some(b't' | b'z' | b'b')) {
                    crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
                }
                match dispatch {
                    Some(b'.' | b'z') => viewport::scroll::reovim_scroll_cursor_halfway(
                        win(),
                        true,
                        false,
                        crate::cursor::hosts::scroll(),
                    ),
                    Some(b'^' | b'-' | b'b') => viewport::scroll::reovim_scroll_cursor_bot(
                        win(),
                        0,
                        true,
                        crate::cursor::hosts::scroll(),
                    ),
                    _ => viewport::scroll::reovim_scroll_cursor_top(
                        win(),
                        0,
                        1,
                        crate::cursor::hosts::scroll(),
                    ),
                }
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(win(), 10);
                crate::value::window::reovim_set_fraction(win(), w);
            }
            Some(b'H' | b'L' | b'h' | b'l') => {
                if matches!(key, Some(b'H' | b'L')) {
                    (*cap).count_one = count
                        .wrapping_mul(load::<i32>(win(), crate::value::window::WIN_VIEW_WIDTH) / 2);
                }
                if load::<i32>(win(), crate::value::window::WIN_WRAP) == 0 {
                    let left = load::<i32>(win(), crate::value::window::WIN_LEFTCOL);
                    let dist = (*cap).count_one;
                    let next = if matches!(dispatch, Some(b'H' | b'h')) {
                        if dist > left {
                            0
                        } else {
                            left.wrapping_sub(dist)
                        }
                    } else {
                        left.wrapping_add(dist)
                    };
                    crate::value::normal_mode::retired::set_leftcol(next);
                }
            }
            Some(b's' | b'e') => {
                if load::<i32>(win(), crate::value::window::WIN_WRAP) == 0 {
                    let mut col = 0;
                    let start = key == Some(b's');
                    if !folded() {
                        let out = &raw mut col;
                        plines::reovim_getvcol(
                            win(),
                            cursor(h),
                            if start { out } else { ptr::null_mut() },
                            ptr::null_mut(),
                            if start { ptr::null_mut() } else { out },
                            crate::cursor::hosts::plines(),
                        );
                    }
                    let col = if start {
                        (i64::from(col) - siso).max(0) as i32
                    } else {
                        let width = load::<i32>(win(), crate::value::window::WIN_VIEW_WIDTH)
                            - viewport::reovim_win_col_off(win(), v);
                        (i64::from(col)
                            .saturating_add(siso)
                            .saturating_sub(i64::from(width))
                            .saturating_add(1))
                        .clamp(0, i64::from(i32::MAX)) as i32
                    };
                    if load::<i32>(win(), crate::value::window::WIN_LEFTCOL) != col {
                        *field(win(), crate::value::window::WIN_LEFTCOL) = col;
                        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(win(), 40);
                    }
                }
            }
            Some(b'P' | b'p') => nv_put(h, cap.cast()),
            Some(b'y') => nv_operator(h, cap.cast()),
            Some(b'F' | b'f') => {
                if crate::value::normal_mode::retired::foldManualAllowed(true) != 0 {
                    (*cap).next = i32::from(b'f');
                    nv_operator(h, cap.cast());
                    *enabled() = 1;
                    if key == Some(b'F') && (*oa).operation == 19 {
                        nv_operator(h, cap.cast());
                        *h.finish_op() = true;
                    }
                } else {
                    clearopbeep(h, oa.cast());
                }
            }
            Some(b'd' | b'D') => {
                if crate::value::normal_mode::retired::foldManualAllowed(false) != 0 {
                    if *h.visual_active() {
                        nv_operator(h, cap.cast());
                    } else {
                        crate::value::normal_mode::retired::deleteFold(
                            win(),
                            pos().line,
                            pos().line,
                            i32::from(key == Some(b'D')),
                            false,
                        );
                    }
                }
            }
            Some(b'E') => {
                if fold::reovim_fold_method_manual(win(), tree) {
                    fold::reovim_fold_clear(win(), tree);
                    viewport::reovim_changed_window_setting(win(), v);
                } else if fold::reovim_fold_method_marker(win(), tree) {
                    crate::value::normal_mode::retired::deleteFold(
                        win(),
                        1,
                        line_count(h),
                        1,
                        false,
                    );
                } else {
                    crate::value::normal_mode::retired::callbacks::fold_erase_error();
                }
            }
            Some(b'n') => *enabled() = 0,
            Some(b'N') => *enabled() = 1,
            Some(b'i') => *enabled() = i32::from(*enabled() == 0),
            Some(b'a' | b'A' | b'c' | b'C' | b'o' | b'O') => {
                let toggle = matches!(key, Some(b'a' | b'A'));
                let close = matches!(key, Some(b'c' | b'C')) || (toggle && !folded());
                let recurse = matches!(key, Some(b'A' | b'C' | b'O'));
                if !toggle && *h.visual_active() {
                    nv_operator(h, cap.cast());
                } else {
                    match (close, recurse) {
                        (true, true) => fold::reovim_fold_close_recursive(pos(), q),
                        (true, false) => fold::reovim_fold_close(pos(), count, q),
                        (false, true) => fold::reovim_fold_open_recursive(pos(), q),
                        (false, false) => fold::reovim_fold_open(pos(), count, q),
                    }
                }
                if close {
                    *enabled() = 1;
                }
            }
            Some(b'v') => fold::reovim_fold_open_cursor(q),
            Some(b'x' | b'X') => {
                *enabled() = 1;
                *field::<bool>(win(), tree.invalid()) = true;
                if key == Some(b'x') {
                    fold::reovim_fold_new_level(q);
                    fold::reovim_fold_open_cursor(q);
                } else {
                    old_level = -1;
                }
            }
            Some(b'm' | b'M') => {
                if key == Some(b'M') {
                    *level() = 0;
                } else if *level() > 0 {
                    *level() = (*level() - i64::from(count)).max(0);
                }
                old_level = -1;
                *enabled() = 1;
            }
            Some(b'r' | b'R') => {
                if key == Some(b'r') {
                    *level() += i64::from(count);
                }
                let depth = i64::from(fold::reovim_fold_deepest_window(win(), control));
                if key == Some(b'R') {
                    *level() = depth;
                    old_level = -1;
                } else {
                    *level() = (*level()).min(depth);
                }
            }
            Some(b'j' | b'k') => {
                if crate::value::normal_mode::retired::foldMoveTo(
                    true,
                    if key == Some(b'j') { FORWARD } else { BACKWARD },
                    count,
                ) == 0
                {
                    clearopbeep(h, oa.cast());
                }
            }
            Some(b'u' | b'g' | b'w' | b'G' | b'W') => {
                if brackets::nv_zg_zw(h, cap, code) == 0 {
                    return;
                }
            }
            Some(b'=') => {
                if !checkclearop(h, oa.cast()) {
                    crate::value::normal_mode::retired::spell_suggest((*cap).count);
                }
            }
            _ => clearopbeep(h, oa.cast()),
        }
        if old_enabled != *enabled() {
            if fold::reovim_fold_method_diff(win(), tree)
                && load::<i32>(win(), crate::value::window::WIN_SCROLLBIND) != 0
            {
                let mut other = *w.first_win();
                while !other.is_null() {
                    if other != win()
                        && fold::reovim_fold_method_diff(other, tree)
                        && load::<i32>(other, crate::value::window::WIN_SCROLLBIND) != 0
                    {
                        *field(other, tree.enabled()) = *enabled();
                        viewport::reovim_changed_window_setting(other, v);
                    }
                    other = load(other, crate::value::window::WIN_NEXT);
                }
            }
            viewport::reovim_changed_window_setting(win(), v);
        }
        if old_level != *level() {
            fold::reovim_fold_new_level(q);
        }
    }
}
export!(reovim_nv_zet,nv_zet,(cap:*mut Command)->());
