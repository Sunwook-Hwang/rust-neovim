//! Dispatch Normal g and z commands against live windows and operator state.
use super::*;
use crate::{
    cursor::{mouse::control::Command, plines, viewport},
    fold,
};

pub fn reovim_nv_g_cmd(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; key/window/visual/operator globals are initialized.
    unsafe {
        let key = cap.next;
        // Normalize only for dispatch. Helpers still see the original keypad key.
        let dispatch = if key == *crate::value::normal_mode::host::keys().add(K_BS) {
            cap.next = 8;
            8
        } else if key == *crate::value::normal_mode::host::keys().add(K_UP) {
            i32::from(b'k')
        } else if key == *crate::value::normal_mode::host::keys().add(K_DOWN) {
            i32::from(b'j')
        } else if key == *crate::value::normal_mode::host::keys().add(K_HOME)
            || key == super::KEYPAD_HOME as i32
        {
            i32::from(b'0')
        } else if key == *crate::value::normal_mode::host::keys().add(K_END)
            || key == 4294953909_usize as i32
        {
            i32::from(b'$')
        } else {
            key
        };
        let k = u8::try_from(dispatch).ok();
        match k {
            Some(1 | 24) => {
                if reovim_base::editor_globals::visual_active() {
                    cap.argument = 1;
                    cap.character = key;
                    cap.next = 0;
                    nv_addsub(cap);
                } else {
                    clearopbeep(&mut cap.operator);
                }
            }
            Some(b'R') => {
                cap.argument = 1;
                nv_replace_mode(cap);
            }
            Some(b'r') => nv_vreplace(cap),
            Some(b'&') => {
                crate::value::normal_mode::retired::do_cmdline_cmd(c"%s//~/&".as_ptr().cast());
            }
            Some(b'v') => nv_gv_cmd(cap),
            Some(b'V') => reovim_base::editor_globals::set_visual_reselect(0),
            Some(b'h' | b'H' | 8) => {
                cap.character = cap.next + i32::from(b'v' - b'h');
                cap.argument = 1;
                visual_commands::nv_visual(cap);
            }
            Some(b'n' | b'N') => {
                if crate::search::patterns::reovim_current_search(
                    cap.count_one,
                    key == i32::from(b'n'),
                ) == 0
                {
                    clearopbeep(&mut cap.operator);
                }
            }
            Some(b'j' | b'k') => {
                let down = k == Some(b'j');
                let moved = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::normal_mode::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::WRAP)
                    != 0
                {
                    screen_motion::nv_screengo(
                        &mut cap.operator,
                        if down { FORWARD } else { BACKWARD },
                        cap.count_one,
                        false,
                    )
                } else {
                    cap.operator.motion = MT_LINE_WISE;
                    let step = if down {
                        crate::value::normal_mode::retired::callbacks::cursor_down_cb
                    } else {
                        crate::value::normal_mode::retired::callbacks::cursor_up_cb
                    };
                    step(cap.count_one, cap.operator.operation == OP_NOP)
                };
                if !moved {
                    clearopbeep(&mut cap.operator);
                }
            }
            Some(b'J') => nv_join(cap),
            Some(b'^' | b'0' | b'm') => screen_motion::nv_g_home_m_cmd(cap),
            Some(b'M') => {
                cap.operator.motion = MT_CHAR_WISE;
                cap.operator.inclusive = false;
                let length = plines::reovim_linetabsize(
                    *crate::value::normal_mode::host::current_win(),
                    (*cursor()).line,
                );
                let count = cap.count;
                crate::value::normal_mode::retired::callbacks::col_advance(
                    if (1..=100).contains(&count) {
                        length.wrapping_mul(count) / 100
                    } else {
                        length / 2
                    },
                );
                set_curswant_later(true);
            }
            Some(b'_') => nv_g_underscore_cmd(cap),
            Some(b'$') => screen_motion::nv_g_dollar_cmd(cap),
            Some(b'*' | b'#' | 0xa3 | 29 | b']') => ident::nv_ident(cap),
            Some(b'e' | b'E') => {
                cap.operator.motion = MT_CHAR_WISE;
                set_curswant_later(true);
                cap.operator.inclusive = true;
                if crate::value::textobject::reovim_bckend_word(
                    cap.count_one,
                    key == i32::from(b'E'),
                    false,
                ) == 0
                {
                    clearopbeep(&mut cap.operator);
                }
            }
            Some(7) => crate::value::operators::reovim_cursor_pos_info(ptr::null_mut()),
            Some(b'i') => nv_gi_cmd(cap),
            Some(b'I') => {
                crate::value::normal_mode::retired::beginline(0);
                if !checkclearopq(&mut cap.operator) {
                    invoke_edit(cap, 0, i32::from(b'g'), 0);
                }
            }
            Some(b'f' | b'F') => ex_commands::nv_gotofile(cap),
            Some(b'\'' | b'`') => {
                if k == Some(b'\'') {
                    cap.argument = 1;
                }
                nv_gomark(cap);
            }
            Some(b's') => crate::command::lifecycle::reovim_cmd_sleep(
                i64::from(cap.count_one.wrapping_mul(1000)),
                false,
            ),
            Some(b'a') => crate::value::normal_mode::retired::callbacks::ascii_info(),
            Some(b'8') => {
                if cap.count == 8 {
                    crate::value::mbyte::reovim_utf_find_illegal();
                } else {
                    crate::value::mbyte::reovim_show_utf8();
                }
            }
            Some(b'<') => crate::message::reovim_show_sb_text(),
            Some(b'g') => {
                cap.argument = 0;
                nv_goto(cap);
            }
            Some(b'q' | b'w' | b'~' | b'u' | b'U' | b'?' | b'@') => {
                if matches!(k, Some(b'q' | b'w')) {
                    cap.operator.cursor_start = *cursor();
                }
                nv_operator(cap);
            }
            Some(b'd' | b'D') => ident::nv_gd(&mut cap.operator, key, cap.count),
            Some(b'p' | b'P') => nv_put(cap),
            Some(b'o') => {
                cap.operator.inclusive = false;
                crate::value::normal_mode::retired::goto_byte(cap.count);
            }
            Some(b'Q') => {
                if !state::check_text_locked(Some(&mut cap.operator))
                    && !checkclearopq(&mut cap.operator)
                {
                    crate::value::normal_mode::retired::do_exmode();
                }
            }
            Some(b',' | b';') => {
                if k == Some(b';') {
                    cap.count_one = -cap.count_one;
                }
                nv_pcmark(cap);
            }
            Some(b't' | b'T') => {
                if !checkclearop(&mut cap.operator) {
                    crate::value::normal_mode::retired::goto_tabpage(if k == Some(b't') {
                        cap.count
                    } else {
                        -cap.count_one
                    });
                }
            }
            Some(9) => {
                if !checkclearop(&mut cap.operator)
                    && !crate::value::window::reovim_goto_tabpage_lastused()
                {
                    clearopbeep(&mut cap.operator);
                }
            }
            Some(b'+' | b'-') => {
                if !checkclearopq(&mut cap.operator) {
                    crate::value::normal_mode::retired::callbacks::undo_timeline(
                        if k == Some(b'-') {
                            -cap.count_one
                        } else {
                            cap.count_one
                        },
                    );
                }
            }
            _ if key == *crate::value::normal_mode::host::keys().add(K_IGNORE) => {}
            _ => {
                // showcmd's mouse list also includes four wheel keys, which g does not handle.
                let ignored = core::slice::from_raw_parts(
                    crate::value::normal_mode::host::showcmd_ignored(),
                    22,
                );
                if ignored[1..11].contains(&key) || ignored[15..21].contains(&key) {
                    reovim_base::editor_globals::set_mod_mask(MOD_MASK_CTRL);
                    crate::cursor::mouse::click::reovim_do_mouse(
                        Some(&mut cap.operator),
                        key,
                        BACKWARD,
                        cap.count_one,
                        false,
                    );
                } else {
                    clearopbeep(&mut cap.operator);
                }
            }
        }
    }
}
pub(super) use reovim_nv_g_cmd as nv_g_cmd;

pub fn reovim_nv_zet(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; fold/window/cursor globals are initialized.
    unsafe {
        let old_enabled = load::<i32>(
            *crate::value::normal_mode::host::current_win(),
            crate::fold::host::enabled(),
        );
        let mut old_level = i64::from(load::<i64>(
            *crate::value::normal_mode::host::current_win(),
            crate::fold::host::foldlevel(),
        ) as i32);
        let siso = crate::options::lifecycle::reovim_get_sidescrolloff_value(
            *crate::value::normal_mode::host::current_win(),
        );
        let mut code = cap.next;
        if (48..=57).contains(&code) && !ex_commands::nv_z_get_count(cap, &mut code) {
            return;
        }
        let original = u8::try_from(cap.next).ok();
        if !matches!(original, Some(b'f' | b'F' | b'j' | b'k'))
            && !(reovim_base::editor_globals::visual_active()
                && matches!(original, Some(b'd' | b'c' | b'C' | b'o' | b'O')))
            && checkclearop(&mut cap.operator)
        {
            return;
        }
        let key = u8::try_from(code).ok();
        if matches!(
            key,
            Some(b'+' | 13 | 10 | b't' | b'.' | b'z' | b'^' | b'-' | b'b')
        ) && cap.count != 0
            && cap.count != (*cursor()).line
        {
            crate::value::normal_mode::retired::setpcmark();
            (*cursor()).line = cap.count.min(line_count());
            crate::value::normal_mode::retired::callbacks::check_col();
        }
        let win = || *crate::value::normal_mode::host::current_win();
        let pos = || *cursor();
        let enabled = || field::<i32>(win(), crate::fold::host::enabled());
        let level = || field::<i64>(win(), crate::fold::host::foldlevel());
        let folded = || {
            crate::value::window::eval_retired::reovim_window_folding(
                win(),
                pos().line,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        let count = cap.count_one;
        let dispatch = if code == super::KEYPAD_ENTER as i32 {
            Some(13)
        } else if code == *crate::value::normal_mode::host::keys().add(K_LEFT) {
            Some(b'h')
        } else if code == *crate::value::normal_mode::host::keys().add(K_RIGHT) {
            Some(b'l')
        } else {
            key
        };
        match dispatch {
            Some(b'+' | 10 | 13 | b't' | b'.' | b'z' | b'^' | b'-' | b'b') => {
                if key == Some(b'+') && cap.count == 0 {
                    viewport::reovim_validate_botline_win(win());
                    (*cursor()).line =
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                            .read(reovim_state::typed_refs::win::BOTLINE)
                            .min(line_count());
                } else if key == Some(b'^') {
                    if cap.count != 0 {
                        viewport::scroll::reovim_scroll_cursor_bot(win(), 0, true);
                        (*cursor()).line =
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                                .read(reovim_state::typed_refs::win::TOPLINE);
                    } else {
                        (*cursor()).line =
                            (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                                .read(reovim_state::typed_refs::win::TOPLINE)
                                - 1)
                            .max(1);
                    }
                }
                if !matches!(dispatch, Some(b't' | b'z' | b'b')) {
                    crate::value::normal_mode::retired::beginline(BL_WHITE | BL_FIX);
                }
                match dispatch {
                    Some(b'.' | b'z') => {
                        viewport::scroll::reovim_scroll_cursor_halfway(win(), true, false)
                    }
                    Some(b'^' | b'-' | b'b') => {
                        viewport::scroll::reovim_scroll_cursor_bot(win(), 0, true)
                    }
                    _ => viewport::scroll::reovim_scroll_cursor_top(win(), 0, 1),
                }
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(win(), 10);
                crate::value::window::reovim_set_fraction(win());
            }
            Some(b'H' | b'L' | b'h' | b'l') => {
                if matches!(key, Some(b'H' | b'L')) {
                    cap.count_one = count.wrapping_mul(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                            / 2,
                    );
                }
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                    .read(reovim_state::typed_refs::win::WRAP)
                    == 0
                {
                    let left = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                        .read(reovim_state::typed_refs::win::LEFTCOL);
                    let dist = cap.count_one;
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
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                    .read(reovim_state::typed_refs::win::WRAP)
                    == 0
                {
                    let mut col = 0;
                    let start = key == Some(b's');
                    if !folded() {
                        let out = &raw mut col;
                        plines::reovim_getvcol(
                            win(),
                            cursor(),
                            if start { out } else { ptr::null_mut() },
                            ptr::null_mut(),
                            if start { ptr::null_mut() } else { out },
                        );
                    }
                    let col = if start {
                        (i64::from(col) - siso).max(0) as i32
                    } else {
                        let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                            - viewport::reovim_win_col_off(win());
                        (i64::from(col)
                            .saturating_add(siso)
                            .saturating_sub(i64::from(width))
                            .saturating_add(1))
                        .clamp(0, i64::from(i32::MAX)) as i32
                    };
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                        .read(reovim_state::typed_refs::win::LEFTCOL)
                        != col
                    {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                            .field(reovim_state::typed_refs::win::LEFTCOL) = col;
                        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(win(), 40);
                    }
                }
            }
            Some(b'P' | b'p') => nv_put(cap),
            Some(b'y') => nv_operator(cap),
            Some(b'F' | b'f') => {
                if crate::value::normal_mode::retired::foldManualAllowed(true) != 0 {
                    cap.next = i32::from(b'f');
                    nv_operator(cap);
                    *enabled() = 1;
                    if key == Some(b'F') && cap.operator.operation == 19 {
                        nv_operator(cap);
                        reovim_base::editor_globals::set_finish_op(true);
                    }
                } else {
                    clearopbeep(&mut cap.operator);
                }
            }
            Some(b'd' | b'D') => {
                if crate::value::normal_mode::retired::foldManualAllowed(false) != 0 {
                    if reovim_base::editor_globals::visual_active() {
                        nv_operator(cap);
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
                if fold::reovim_fold_method_manual(win()) {
                    fold::reovim_fold_clear(win());
                    viewport::reovim_changed_window_setting(win());
                } else if fold::reovim_fold_method_marker(win()) {
                    crate::value::normal_mode::retired::deleteFold(
                        win(),
                        1,
                        line_count(),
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
                if !toggle && reovim_base::editor_globals::visual_active() {
                    nv_operator(cap);
                } else {
                    match (close, recurse) {
                        (true, true) => fold::reovim_fold_close_recursive(pos()),
                        (true, false) => fold::reovim_fold_close(pos(), count),
                        (false, true) => fold::reovim_fold_open_recursive(pos()),
                        (false, false) => fold::reovim_fold_open(pos(), count),
                    }
                }
                if close {
                    *enabled() = 1;
                }
            }
            Some(b'v') => fold::reovim_fold_open_cursor(),
            Some(b'x' | b'X') => {
                *enabled() = 1;
                *field::<bool>(win(), crate::fold::host::invalid()) = true;
                if key == Some(b'x') {
                    fold::reovim_fold_new_level();
                    fold::reovim_fold_open_cursor();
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
                let depth = i64::from(fold::reovim_fold_deepest_window(win()));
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
                    clearopbeep(&mut cap.operator);
                }
            }
            Some(b'u' | b'g' | b'w' | b'G' | b'W') => {
                if brackets::nv_zg_zw(cap, code) == 0 {
                    return;
                }
            }
            Some(b'=') => {
                if !checkclearop(&mut cap.operator) {
                    crate::value::normal_mode::retired::spell_suggest(cap.count);
                }
            }
            _ => clearopbeep(&mut cap.operator),
        }
        if old_enabled != *enabled() {
            if fold::reovim_fold_method_diff(win())
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win())
                    .read(reovim_state::typed_refs::win::SCROLLBIND)
                    != 0
            {
                let mut other = *crate::value::window::host::first_win();
                while !other.is_null() {
                    if other != win()
                        && fold::reovim_fold_method_diff(other)
                        && reovim_state::typed_refs::WindowRef::from_raw_unchecked(other)
                            .read(reovim_state::typed_refs::win::SCROLLBIND)
                            != 0
                    {
                        *field(other, crate::fold::host::enabled()) = *enabled();
                        viewport::reovim_changed_window_setting(other);
                    }
                    other = reovim_state::typed_refs::WindowRef::from_raw_unchecked(other)
                        .read(reovim_state::typed_refs::win::NEXT)
                        .cast();
                }
            }
            viewport::reovim_changed_window_setting(win());
        }
        if old_level != *level() {
            fold::reovim_fold_new_level();
        }
    }
}
