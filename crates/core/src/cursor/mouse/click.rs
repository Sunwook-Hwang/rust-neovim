//! Complete click/popup/selection control, with invocation-local borrowed callback arguments.
use super::*;
use crate::input::buffer::OperatorArguments;
use crate::{
    input::{buffer as input_buffer, register},
    value::{Payload, Value},
};
#[repr(C)]
pub struct Host {
    pub control: *const control::Host,
    pub jump: *const jump::Host,
    pub registers: *const register::RegisterHost,
    pub evaluator: *const crate::value::expression::evaluator::EvaluatorHost,
    pub values: *const crate::value::control::ControlHost,
    pub provider: *const crate::value::expression::evaluator::provider::ProviderHost,
    pub menu: *const c_void,
    pub search: *const crate::search::patterns::SearchHost,
    pub buffer_types: *const crate::storage::buffer::Host,
    pub got_click: *mut bool,
    pub in_tab_line: *mut bool,
    pub original_cursor: *mut Position,
    pub paste_start: *mut Position,
    pub finish_operator: *const bool,
}
fn less(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn equal(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) == (b.line, b.col, b.extra)
}
unsafe fn click(h: &Host, defs: *mut crate::statusline::ClickDefinition, col: i32, button: i32) {
    unsafe {
        let control = &*h.control;
        let masks = *control.modifiers;
        let mut modifiers = [
            if masks & 2 != 0 { b's' } else { b' ' },
            if masks & 4 != 0 { b'c' } else { b' ' },
            if masks & 8 != 0 { b'a' } else { b' ' },
            if masks & 16 != 0 { b'm' } else { b' ' },
            0,
        ];
        let b = match button {
            0 => c"l",
            2 => c"r",
            1 => c"m",
            0x300 => c"x1",
            0x400 => c"x2",
            _ => c"?",
        };
        let number = |n| Value {
            kind: 1,
            lock: 2,
            data: Payload { number: n },
        };
        let string = |p| Value {
            kind: 2,
            lock: 2,
            data: Payload { string: p },
        };
        let def = defs.add(col as usize);
        let mut args = [
            number(i64::from((*def).tab)),
            number(match masks & 0x60 {
                0x60 => 4,
                0x40 => 3,
                0x20 => 2,
                _ => 1,
            }),
            string(b.as_ptr().cast_mut().cast()),
            string(modifiers.as_mut_ptr()),
        ];
        let mut ret = Value {
            kind: 0,
            lock: 0,
            data: Payload { number: 0 },
        };
        crate::value::expression::evaluator::reovim_call_vim_function(
            h.evaluator,
            (*def).function,
            4,
            args.as_mut_ptr(),
            &mut ret,
        );
        crate::value::control::reovim_value_clear_full(h.values, &mut ret);
        *h.got_click = false;
    }
}
unsafe fn popup(h: &Host, button: i32, area: i32, mut pos: Position) -> i32 {
    unsafe {
        let control = &*h.control;
        let m = &*control.mouse;
        let v = &*m.viewport;
        let wh = &*v.windows;
        let mut flags = 0;
        if core::ffi::CStr::from_ptr((*m.model).cast()) == c"popup_setpos" {
            if *wh.visual_active {
                if area != 1 {
                    flags = 0x10;
                } else {
                    let current = *position(v, *wh.current_win);
                    let visual = *wh.visual;
                    let mode = *(*crate::input::buffer::buffer_hf::state()).visual_mode;
                    if mode == i32::from(b'V') {
                        if (current.line <= visual.line
                            && (pos.line < current.line || visual.line < pos.line))
                            || (visual.line < current.line
                                && (pos.line < visual.line || current.line < pos.line))
                        {
                            flags = 0x10;
                        }
                    } else if ((!less(visual, current))
                        && (less(pos, current) || less(visual, pos)))
                        || (less(visual, current) && (less(pos, visual) || less(current, pos)))
                    {
                        flags = 0x10;
                    } else if mode == 22 {
                        let (mut left, mut right) = (0, 0);
                        plines::reovim_getvcols(
                            *wh.current_win,
                            position(v, *wh.current_win),
                            wh.visual,
                            &mut left,
                            &mut right,
                            v.text,
                        );
                        plines::reovim_getvcol(
                            *wh.current_win,
                            &mut pos,
                            ptr::null_mut(),
                            ptr::addr_of_mut!(pos.col),
                            ptr::null_mut(),
                            v.text,
                        );
                        if pos.col < left || pos.col > right {
                            flags = 0x10;
                        }
                    }
                }
            } else {
                flags = 0x10;
            }
        }
        if flags != 0 {
            flags = jump::reovim_jump_to_mouse(flags, ptr::null_mut(), button, h.jump);
            crate::screen::reovim_redraw_curbuf_later(
                if *wh.visual_active { 20 } else { 10 },
                v.screen,
            );
            crate::screen::reovim_update_screen(v.screen);
            crate::screen::reovim_setcursor(v.screen);
            crate::ui::reovim_ui_flush((*(*v.screen).messages).ui);
        }
        crate::menu::execution::reovim_show_popupmenu(
            *control.state,
            *wh.visual_active,
            *crate::input::buffer::buffer_hf::visual_select(),
            *h.finish_operator,
        );
        *h.got_click = false;
        flags
    }
}
unsafe fn character(h: &Host, p: *const Position) -> i32 {
    unsafe {
        let v = &*(*(*h.control).mouse).viewport;
        crate::storage::memline::reovim_ml_position_char(p, (*v.cursor).memline)
    }
}
unsafe fn word_character(m: &super::Host, c: i32) -> bool {
    unsafe {
        let v = &*m.viewport;
        crate::unicode::reovim_isword(
            c,
            field::<u64>(*(*v.windows).current_buf, m.buffer_chartab),
            (*v.text).property,
        )
    }
}
/// # Safety
/// The live editor mouse event, operator and reentrant services satisfy the Native click contract.
pub unsafe extern "C" fn reovim_do_mouse(
    oap: *mut OperatorArguments,
    c: i32,
    mut dir: i32,
    count: i32,
    fixindent: bool,
    host: *const Host,
) -> bool {
    unsafe {
        let h = &*host;
        let control = &*h.control;
        let j = &*h.jump;
        let m = &*control.mouse;
        let v = &*m.viewport;
        let wh = &*v.windows;
        let registers = &*h.registers;
        let b = &*crate::input::register::reg_hf::buffers();
        let state = control.state;
        let modifiers = control.modifiers.cast_mut();
        let (mut button, mut is_click, mut is_drag);
        loop {
            is_click = false;
            is_drag = false;
            button = crate::keycodes::reovim_get_mouse_button(
                (c.wrapping_neg() as u32 >> 8 & 255) as i32,
                &mut is_click,
                &mut is_drag,
                crate::input::buffer::buffer_hf::keys(),
            );
            if is_drag
                && *crate::input::buffer::buffer_hf::key_stuffed() == 0
                && input_buffer::reovim_vpeekc(b) != 0
            {
                let (g, r, col) = (*m.grid, *m.row, *m.col);
                let next = input_buffer::reovim_safe_vgetc(b);
                if c == next {
                    continue;
                }
                input_buffer::reovim_vungetc(next, b);
                *m.grid.cast_mut() = g;
                *m.row.cast_mut() = r;
                *m.col.cast_mut() = col;
            }
            break;
        }
        if c == (*m.keys)[5] {
            return false;
        }
        if is_click {
            *h.got_click = true;
        } else {
            if !*h.got_click {
                return false;
            }
            if !is_drag {
                *h.got_click = false;
                if *h.in_tab_line {
                    *h.in_tab_line = false;
                    return false;
                }
            }
        }
        if is_click && *modifiers & 4 != 0 && button == 2 {
            if *state & 0x10 != 0 {
                input_buffer::reovim_stuffcharReadbuff(15, b);
            }
            if count > 1 {
                input_buffer::reovim_stuffnumReadbuff(count, b);
            }
            input_buffer::reovim_stuffcharReadbuff(20, b);
            *h.got_click = false;
            return false;
        }
        if *modifiers & 4 != 0 && button != 0 {
            return false;
        }
        let model = **m.model == b'p';
        if *modifiers & (2 | 4 | 8 | 16) != 0
            && (!is_click || *modifiers & 0x60 != 0 || button == 1)
            && !(*modifiers & (2 | 8) != 0 && model && button == 0)
            && !(*modifiers & 8 != 0 && !model && button == 2)
        {
            return false;
        }
        if !is_click && button == 1 {
            return false;
        }
        let mut regname = if oap.is_null() { 0 } else { (*oap).register };
        if button == 1 {
            if *state == 1 {
                if !oap.is_null() && (*oap).operation != 0 {
                    super::retired::clearopbeep(oap.cast());
                    return false;
                }
                if *wh.visual_active {
                    if *crate::input::buffer::buffer_hf::visual_select() {
                        input_buffer::reovim_stuffcharReadbuff(7, b);
                        input_buffer::reovim_stuffReadbuff(c"\"+p".as_ptr().cast(), b);
                    } else {
                        input_buffer::reovim_stuffcharReadbuff(121, b);
                        input_buffer::reovim_stuffcharReadbuff((*m.keys)[6], b);
                    }
                    return false;
                }
            } else if *state & 0x10 == 0 {
                return false;
            }
            if *state & 0x10 != 0 {
                if regname == 46 {
                    register::reovim_insert_reg(regname, ptr::null_mut(), true, registers);
                } else {
                    if regname == 0
                        && crate::value::expression::evaluator::provider::reovim_provider_has(
                            h.provider,
                            c"clipboard".as_ptr().cast(),
                            false,
                        )
                    {
                        regname = 42;
                    }
                    let mut reg = ptr::null_mut();
                    if *state & 0x100 != 0
                        && !register::reovim_yank_register_mline(regname, &mut reg, registers)
                    {
                        register::reovim_insert_reg(regname, reg, true, registers);
                    } else {
                        register::put::reovim_do_put(
                            regname,
                            reg,
                            -1,
                            1,
                            i32::from(fixindent) | 2,
                            crate::input::register::reg_hf::put_host(),
                        );
                        input_buffer::reovim_AppendCharToRedobuff(18, b);
                        input_buffer::reovim_AppendCharToRedobuff(
                            if fixindent { 16 } else { 15 },
                            b,
                        );
                        input_buffer::reovim_AppendCharToRedobuff(
                            if regname == 0 { 34 } else { regname },
                            b,
                        );
                    }
                }
                return false;
            }
        }
        let mut flags = if is_click { 0 } else { 1 | 4 };
        let old = *wh.current_win;
        if !(*control.tab_clicks).is_null() {
            if *m.grid <= 1
                && *m.row == 0
                && load::<i32>(*wh.first_win, crate::value::window::WIN_ROW) > 0
            {
                if is_drag {
                    if *h.in_tab_line {
                        control::reovim_move_tab_to_mouse(control);
                    }
                    return false;
                }
                if is_click && *wh.cmdwin_type == 0 && *m.col < *wh.columns {
                    let def = (*control.tab_clicks).add(*m.col as usize);
                    let tab = (*def).tab;
                    *h.in_tab_line = true;
                    match (*def).kind {
                        0 => {}
                        1 => {
                            if button != 1 {
                                if *modifiers & 0x60 == 0x20 {
                                    crate::value::window::eval_retired::end_visual_mode();
                                    crate::command::navigation::reovim_ex_new_tab(
                                        control.navigation,
                                    );
                                    crate::value::window::reovim_tabpage_move(
                                        if tab == 0 { 9999 } else { tab - 1 },
                                        wh,
                                    );
                                } else {
                                    crate::value::window::reovim_goto_tabpage(tab, wh);
                                    if *wh.current_win != old {
                                        crate::value::window::eval_retired::end_visual_mode();
                                    }
                                }
                            } else {
                                control::reovim_mouse_tab_close(tab, control);
                            }
                        }
                        2 => control::reovim_mouse_tab_close(tab, control),
                        3 => click(h, *control.tab_clicks, *m.col, button),
                        _ => {}
                    }
                }
                return true;
            } else if is_drag && *h.in_tab_line {
                control::reovim_move_tab_to_mouse(control);
                return false;
            }
        }
        let mut area = 0;
        let mut mouse_pos = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        if model {
            area = super::mouse_position(m, &mut mouse_pos);
            if area & (2 | 0x800 | 0x1000) == 0 && button == 2 && *modifiers & 6 == 0 {
                if !is_click {
                    return false;
                }
                return popup(h, button, area, mouse_pos) & 0x100 != 0;
            }
            if area & (2 | 0x800 | 0x1000) == 0 && button == 0 && *modifiers & (2 | 8) != 0 {
                button = 2;
                *modifiers &= !2;
            }
        }
        let mut end = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut start = end;
        let mouse_visual = crate::ui::reovim_ui_mouse_has(118, (*(*v.screen).messages).ui);
        if *state & (1 | 0x10) != 0 && *modifiers & 6 == 0 {
            if button == 0 && mouse_visual {
                if is_click {
                    if *wh.visual_active {
                        flags |= 0x10;
                    }
                } else {
                    flags |= 2;
                }
            } else if button == 2 && mouse_visual {
                if is_click && *wh.visual_active {
                    let p = *position(v, *wh.current_win);
                    if less(p, *wh.visual) {
                        start = p;
                        end = *wh.visual;
                    } else {
                        start = *wh.visual;
                        end = p;
                    }
                }
                flags |= 2 | 1;
            } else if button == 2 {
                flags |= 1;
            }
        }
        if !is_drag && !oap.is_null() && (*oap).operation != 0 {
            *h.got_click = false;
            (*oap).motion = 0;
        }
        if !is_click && !is_drag {
            flags |= 0x20;
        }
        let old_active = *wh.visual_active;
        let saved = *position(v, *wh.current_win);
        if !*wh.visual_active || mouse_visual {
            flags = jump::reovim_jump_to_mouse(
                flags,
                if oap.is_null() {
                    ptr::null_mut()
                } else {
                    ptr::addr_of_mut!((*oap).inclusive)
                },
                button,
                h.jump,
            );
        }
        let moved = flags & 0x100 != 0;
        let winbar = flags & 0x800 != 0;
        let statuscol = flags & 0x1000 != 0;
        let status = flags & 2 != 0;
        let global = status && crate::value::window::reovim_global_stl_height(wh) > 0;
        let separator = flags & 4 != 0;
        if (winbar || status || statuscol) && is_click {
            let (mut g, mut r, mut col) = (*m.grid, *m.row, *m.col);
            let w = inner(m, &mut g, &mut r, &mut col);
            if w.is_null() {
                return false;
            }
            let mut defs = load::<*mut crate::statusline::ClickDefinition>(
                w,
                if status {
                    crate::value::window::WIN_STATUS_CLICK
                } else if winbar {
                    crate::value::window::WIN_BAR_CLICK
                } else {
                    crate::value::window::WIN_STATUSCOL_CLICK
                },
            );
            if global {
                defs = load(*wh.current_win, crate::value::window::WIN_STATUS_CLICK);
                col = *m.col;
            }
            if statuscol && load::<i32>(w, crate::screen::WIN_RIGHTLEFT) != 0 {
                col = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col - 1;
            }
            if (statuscol
                && col >= load::<usize>(w, crate::value::window::WIN_STATUSCOL_CLICK_SIZE) as i32)
                || (status
                    && col
                        >= load::<usize>(
                            if global { *wh.current_win } else { w },
                            crate::value::window::WIN_STATUS_CLICK_SIZE,
                        ) as i32)
            {
                return false;
            }
            if !defs.is_null() {
                match (*defs.add(col as usize)).kind {
                    0 => {
                        if statuscol && **m.model == b'p' && button == 2 && *modifiers & 6 == 0 {
                            popup(h, button, area, mouse_pos);
                        }
                    }
                    3 => click(h, defs, col, button),
                    _ => {
                        debug_assert!(false, "Native window click definition");
                    }
                }
            }
            if !(statuscol && flags & (0x200 | 0x400) != 0) {
                return false;
            }
        } else if winbar || statuscol {
            return false;
        }
        if *wh.current_win != old && !oap.is_null() && (*oap).operation != 0 {
            super::retired::clearop(oap.cast());
        }
        if *modifiers == 0 && !is_drag && flags & (0x200 | 0x400) != 0 && button == 0 {
            super::retired::reovim_mouse_fold(*position(v, *wh.current_win), flags & 0x400 != 0);
            if *wh.current_win == old {
                *position(v, *wh.current_win) = saved;
            }
        }
        if *wh.visual_active
            && is_drag
            && crate::options::reovim_get_scrolloff_value(*wh.current_win, v.options) != 0
        {
            *j.dragging.cast_mut() = if *m.row == 0 { 2 } else { 1 };
        }
        if is_drag && *m.row < 0 && !status {
            super::super::viewport::scroll::reovim_scroll_redraw(0, 1, v.scroll);
            *m.row.cast_mut() = 0;
        }
        let mode = (*crate::input::buffer::buffer_hf::state())
            .visual_mode
            .cast_mut();
        let old_mode = *mode;
        if start.line != 0 {
            if *modifiers & 8 != 0 {
                *mode = 22;
            }
            if *mode == 22 {
                let (mut left, mut right) = (0, 0);
                plines::reovim_getvcols(
                    *wh.current_win,
                    &mut start,
                    &mut end,
                    &mut left,
                    &mut right,
                    v.text,
                );
                end.col = if load::<i32>(*wh.current_win, crate::value::window::WIN_CURSWANT)
                    > (left + right) / 2
                {
                    left
                } else {
                    right
                };
                if (*position(v, *wh.current_win)).line >= (start.line + end.line) / 2 {
                    end.line = start.line;
                }
                start = *position(v, *wh.current_win);
                *position(v, *wh.current_win) = end;
                jump::advance(v, *wh.current_win, end.col);
                *wh.visual = *position(v, *wh.current_win);
                *position(v, *wh.current_win) = start;
            } else {
                let p = *position(v, *wh.current_win);
                *wh.visual = if less(p, start) {
                    end
                } else if less(end, p) {
                    start
                } else if end.line == start.line {
                    if p.col - start.col > end.col - p.col {
                        start
                    } else {
                        end
                    }
                } else {
                    let diff = (p.line - start.line) - (end.line - p.line);
                    if diff > 0 {
                        start
                    } else if diff < 0 || p.col < (start.col + end.col) / 2 {
                        end
                    } else {
                        start
                    }
                };
            }
        } else if *state & 0x10 != 0 && *wh.visual_active {
            input_buffer::reovim_stuffcharReadbuff(15, b);
        }
        if button == 1 {
            if regname == 0
                && crate::value::expression::evaluator::provider::reovim_provider_has(
                    h.provider,
                    c"clipboard".as_ptr().cast(),
                    false,
                )
            {
                regname = 42;
            }
            let mut reg = ptr::null_mut();
            if register::reovim_yank_register_mline(regname, &mut reg, registers) {
                if *j.past_bottom {
                    dir = 1;
                }
            } else if *j.past_eol {
                dir = 1;
            }
            let (c1, c2) = if fixindent {
                (if dir == -1 { 91 } else { 93 }, 112)
            } else {
                (if dir == 1 { 112 } else { 80 }, 0)
            };
            super::retired::prep_redo(regname, count, 0, c1, 0, c2, 0);
            if *crate::input::buffer::buffer_hf::restart_edit() != 0 {
                *h.paste_start = *position(v, *wh.current_win);
            }
            register::put::reovim_do_put(
                regname,
                reg,
                dir,
                count,
                i32::from(fixindent) | 2,
                crate::input::register::reg_hf::put_host(),
            );
        } else if (*modifiers & 4 != 0 || *modifiers & 0x60 == 0x20)
            && crate::storage::buffer::reovim_buffer_type(*wh.current_buf, 2, h.buffer_types)
        {
            crate::command::ex_docmd_retired::do_cmdline_cmd(
                if load::<*mut c_void>(*wh.current_win, crate::value::window::WIN_LLIST).is_null() {
                    c".cc"
                } else {
                    c".ll"
                }
                .as_ptr()
                .cast(),
            );
            *h.got_click = false;
        } else if *modifiers & 4 != 0
            || (load::<bool>(*wh.current_buf, crate::value::window::BUFFER_HELP)
                && *modifiers & 0x60 == 0x20)
        {
            if *state & 0x10 != 0 {
                input_buffer::reovim_stuffcharReadbuff(15, b);
            }
            input_buffer::reovim_stuffcharReadbuff(29, b);
            *h.got_click = false;
        } else if *modifiers & 2 != 0 {
            if *state & 0x10 != 0
                || (*wh.visual_active && *crate::input::buffer::buffer_hf::visual_select())
            {
                input_buffer::reovim_stuffcharReadbuff(15, b);
            }
            input_buffer::reovim_stuffcharReadbuff(if button == 0 { 42 } else { 35 }, b);
        } else if status || separator {
        } else if *modifiers & 0x60 != 0 && *state & (1 | 0x10) != 0 && mouse_visual {
            if is_click || !*wh.visual_active {
                if *wh.visual_active {
                    *h.original_cursor = *wh.visual;
                } else {
                    *wh.visual = *position(v, *wh.current_win);
                    *h.original_cursor = *wh.visual;
                    *wh.visual_active = true;
                    *wh.visual_reselect = 1;
                    super::retired::may_start_select(111);
                    super::reovim_setmouse(m);
                }
                match *modifiers & 0x60 {
                    0x20 => *mode = if *modifiers & 8 != 0 { 22 } else { 118 },
                    0x40 => *mode = 86,
                    0x60 => *mode = 22,
                    _ => {}
                }
            }
            if *modifiers & 0x60 == 0x20 {
                let mut matched = ptr::null_mut();
                if is_click {
                    end = *position(v, *wh.current_win);
                    while matches!(character(h, &end), 9 | 32) {
                        crate::storage::memline::reovim_ml_increment(&mut end, (*v.cursor).memline);
                    }
                    if !oap.is_null() {
                        (*oap).motion = 0;
                    }
                    if !oap.is_null()
                        && *mode == 118
                        && !word_character(m, character(h, &end))
                        && equal(*position(v, *wh.current_win), *wh.visual)
                    {
                        matched = crate::search::patterns::reovim_findmatchlimit(
                            oap.cast(),
                            0,
                            0,
                            0,
                            h.search,
                        );
                    }
                    if !matched.is_null() {
                        *position(v, *wh.current_win) = *matched;
                        if (*oap).motion == 1 {
                            *mode = 86;
                        } else if **(*v.cursor).selection == b'e' {
                            if less(*position(v, *wh.current_win), *wh.visual) {
                                (*wh.visual).col += 1;
                            } else {
                                (*position(v, *wh.current_win)).col += 1;
                            }
                        }
                    }
                }
                if matched.is_null() && (is_click || is_drag) {
                    if less(*position(v, *wh.current_win), *h.original_cursor) {
                        super::word_start(m, position(v, *wh.current_win));
                        super::word_end(m, wh.visual);
                    } else {
                        super::word_start(m, wh.visual);
                        let p = crate::storage::memline::reovim_ml_position(
                            position(v, *wh.current_win),
                            (*v.cursor).memline,
                        );
                        if **(*v.cursor).selection == b'e' && *p != 0 {
                            (*position(v, *wh.current_win)).col +=
                                crate::grapheme::reovim_utfc_ptr2len(
                                    p,
                                    (*(*v.cursor).mbyte).compose,
                                );
                        }
                        super::word_end(m, position(v, *wh.current_win));
                    }
                }
                *field::<i32>(*wh.current_win, crate::value::window::WIN_SET_CURSWANT) = 1;
            }
            if is_click {
                crate::screen::reovim_redraw_curbuf_later(20, v.screen);
            }
        } else if *wh.visual_active && !old_active {
            *mode = if *modifiers & 8 != 0 { 22 } else { 118 };
        }
        if (!*wh.visual_active && old_active && *wh.mode_displayed)
            || (*wh.visual_active
                && *j.showmode != 0
                && *wh.message_silent == 0
                && (!old_active || *mode != old_mode))
        {
            *j.redraw_commandline = true;
        }
        moved
    }
}
/// # Safety
/// Click definitions and callback names are live until synchronous dispatch starts.
pub unsafe extern "C" fn reovim_call_click_def_func(
    defs: *mut crate::statusline::ClickDefinition,
    col: i32,
    button: i32,
    h: *const Host,
) {
    unsafe { click(&*h, defs, col, button) }
}
/// # Safety
/// Position and menu/editor state obey the original synchronous popup contract.
pub unsafe extern "C" fn reovim_do_popup(
    button: i32,
    area: i32,
    pos: Position,
    h: *const Host,
) -> i32 {
    unsafe { popup(&*h, button, area, pos) }
}
/// # Safety
/// Command/operator arguments retain their Native invocation lifetime.
pub unsafe extern "C" fn reovim_nv_mouse(cap: *mut control::Command, h: *const Host) {
    unsafe {
        reovim_do_mouse(
            (*cap).operator,
            (*cap).character,
            -1,
            (*cap).count_one,
            false,
            h,
        );
    }
}
/// # Safety
/// Insert mode observes window validity and reacquires current state after click/arrow callbacks.
pub unsafe extern "C" fn reovim_ins_mouse(c: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        let control = &*h.control;
        let m = &*control.mouse;
        let v = &*m.viewport;
        let wh = &*v.windows;
        let arrow = &*control.arrow;
        let j = &*h.jump;
        let old = *wh.current_win;
        crate::input::edit::ui::reovim_undisplay_dollar(
            &raw const crate::input::edit::retired::reovim_insert_ui_host,
        );
        let mut pos = *position(v, *wh.current_win);
        if reovim_do_mouse(ptr::null_mut(), c, -1, 1, false, h) {
            let new = *wh.current_win;
            if *wh.current_win != old
                && crate::value::window::control::reovim_win_valid(old, j.window_control)
            {
                *wh.current_win = old;
                *wh.current_buf = buffer(v, old);
                if crate::storage::buffer::reovim_buffer_type(*wh.current_buf, 4, h.buffer_types) {
                    *field::<i32>(*wh.current_buf, crate::value::window::BUF_PROMPT_INSERT) = 65;
                }
            }
            crate::input::edit::arrow::reovim_start_arrow(
                if *wh.current_win == old {
                    &mut pos
                } else {
                    ptr::null_mut()
                },
                arrow,
            );
            if *wh.current_win != new
                && crate::value::window::control::reovim_win_valid(new, (*h.jump).window_control)
            {
                *wh.current_win = new;
                *wh.current_buf = buffer(v, new);
            }
            crate::input::edit::reovim_set_can_cindent(
                true,
                &raw const crate::input::edit::retired::reovim_edit_host,
            );
        }
        crate::screen::reovim_redraw_statuslines(v.screen);
    }
}

/// # Safety
/// `out` points to `capacity` writable size values.
pub unsafe extern "C" fn reovim_mouse_click_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<Host>(),
        core::mem::align_of::<Host>(),
        core::mem::offset_of!(Host, control),
        core::mem::offset_of!(Host, jump),
        core::mem::offset_of!(Host, registers),
        core::mem::offset_of!(Host, evaluator),
        core::mem::offset_of!(Host, values),
        core::mem::offset_of!(Host, provider),
        core::mem::offset_of!(Host, menu),
        core::mem::offset_of!(Host, search),
        core::mem::offset_of!(Host, buffer_types),
        core::mem::offset_of!(Host, got_click),
        core::mem::offset_of!(Host, in_tab_line),
        core::mem::offset_of!(Host, original_cursor),
        core::mem::offset_of!(Host, paste_start),
        core::mem::offset_of!(Host, finish_operator),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
