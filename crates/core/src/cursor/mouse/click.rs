//! Complete click/popup/selection control, with invocation-local borrowed callback arguments.
use super::*;
use crate::input::buffer::OperatorArguments;
use crate::{
    input::{buffer as input_buffer, register},
    value::{Payload, Value},
};
#[repr(transparent)]
pub struct Host(pub u8);
fn less(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn equal(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) == (b.line, b.col, b.extra)
}
unsafe fn click(defs: *mut crate::statusline::ClickDefinition, col: i32, button: i32) {
    unsafe {
        let masks = *(&raw const crate::startup::globals_retired::mod_mask).cast::<i32>();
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
            &raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host,
            (*def).function,
            4,
            args.as_mut_ptr(),
            &mut ret,
        );
        crate::value::control::reovim_value_clear_full(
            &raw const crate::value::typval_retired::reovim_value_control_host,
            &mut ret,
        );
        super::retired::got_click = false;
    }
}
unsafe fn popup(button: i32, area: i32, mut pos: Position) -> i32 {
    unsafe {
        let v = viewport();
        let wh = &*crate::host_tables::window();
        let mut flags = 0;
        if core::ffi::CStr::from_ptr((*mouse_model()).cast()) == c"popup_setpos" {
            if *wh.visual_active() {
                if area != 1 {
                    flags = 0x10;
                } else {
                    let current = *position(v, *wh.current_win());
                    let visual = *wh.visual();
                    let mode = *crate::input::state::state_hf::visual_mode();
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
                            *wh.current_win(),
                            position(v, *wh.current_win()),
                            wh.visual(),
                            &mut left,
                            &mut right,
                            crate::host_tables::plines(),
                        );
                        plines::reovim_getvcol(
                            *wh.current_win(),
                            &mut pos,
                            ptr::null_mut(),
                            ptr::addr_of_mut!(pos.col),
                            ptr::null_mut(),
                            crate::host_tables::plines(),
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
            flags = jump::reovim_jump_to_mouse(
                flags,
                ptr::null_mut(),
                button,
                &raw const super::retired::reovim_mouse_jump_host,
            );
            crate::screen::reovim_redraw_curbuf_later(
                if *wh.visual_active() { 20 } else { 10 },
                (&raw const crate::screen::retired::reovim_screen_host),
            );
            crate::screen::reovim_update_screen(
                (&raw const crate::screen::retired::reovim_screen_host),
            );
            crate::screen::reovim_setcursor(
                (&raw const crate::screen::retired::reovim_screen_host),
            );
            crate::ui::reovim_ui_flush(
                (*crate::screen::retired::reovim_screen_host.messages()).ui(),
            );
        }
        crate::menu::execution::reovim_show_popupmenu(
            *(&raw const crate::startup::globals_retired::State).cast::<i32>(),
            *wh.visual_active(),
            *crate::input::buffer::buffer_hf::visual_select(),
            *(&raw const crate::startup::globals_retired::finish_op).cast::<bool>(),
        );
        super::retired::got_click = false;
        flags
    }
}
unsafe fn character(p: *const Position) -> i32 {
    unsafe {
        let _v = viewport();
        crate::storage::memline::reovim_ml_position_char(p, crate::host_tables::memline())
    }
}
unsafe fn word_character(c: i32) -> bool {
    unsafe {
        let _v = viewport();
        crate::unicode::reovim_isword(
            c,
            field::<u64>(
                *(*crate::host_tables::window()).current_buf(),
                BUFFER_CHARTAB,
            ),
            crate::value::mbyte::retired::reovim_unicode_property,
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
    _host: *const Host,
) -> bool {
    unsafe {
        let v = viewport();
        let wh = &*crate::host_tables::window();
        let registers = &crate::input::register::retired::reovim_register_host;
        let b = &*crate::input::register::reg_hf::buffers();
        let state = (&raw const crate::startup::globals_retired::State).cast::<i32>();
        let modifiers = (&raw mut crate::startup::globals_retired::mod_mask).cast::<i32>();
        let tab_clicks = (&raw const crate::startup::globals_retired::tab_page_click_defs)
            .cast::<*mut crate::statusline::ClickDefinition>();
        let provider =
            &raw const crate::value::expression::evaluator::funcs_retired::native::reovim_provider_host;
        let search = &raw const crate::search::patterns::retired::reovim_search_host;
        let buffer_types = (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host)
            .cast::<crate::storage::buffer::Host>();
        let got_click = &raw mut super::retired::got_click;
        let in_tab_line = &raw mut super::retired::reovim_click_in_tab_line;
        let original_cursor = &raw mut super::retired::reovim_click_original_cursor;
        let paste_start =
            (&raw mut crate::startup::globals_retired::where_paste_started).cast::<Position>();
        let dragging = (&raw mut crate::startup::globals_retired::mouse_dragging).cast::<i32>();
        let past_bottom =
            (&raw const crate::startup::globals_retired::mouse_past_bottom).cast::<bool>();
        let past_eol = (&raw const crate::startup::globals_retired::mouse_past_eol).cast::<bool>();
        let showmode = (&raw const crate::startup::globals_retired::p_smd).cast::<i32>();
        let redraw_commandline =
            (&raw mut crate::startup::globals_retired::redraw_cmdline).cast::<bool>();
        let control_host = &raw const super::retired::reovim_mouse_control_host;
        let jump_host = &raw const super::retired::reovim_mouse_jump_host;
        let mouse_host = &raw const super::retired::reovim_mouse_host;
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
                let (g, r, col) = (*mouse_grid(), *mouse_row(), *mouse_col());
                let next = input_buffer::reovim_safe_vgetc(b);
                if c == next {
                    continue;
                }
                input_buffer::reovim_vungetc(next, b);
                *mouse_grid() = g;
                *mouse_row() = r;
                *mouse_col() = col;
            }
            break;
        }
        if c == super::retired::reovim_mouse_keys[5] {
            return false;
        }
        if is_click {
            *got_click = true;
        } else {
            if !*got_click {
                return false;
            }
            if !is_drag {
                *got_click = false;
                if *in_tab_line {
                    *in_tab_line = false;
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
            *got_click = false;
            return false;
        }
        if *modifiers & 4 != 0 && button != 0 {
            return false;
        }
        let model = **mouse_model() == b'p';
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
                if *wh.visual_active() {
                    if *crate::input::buffer::buffer_hf::visual_select() {
                        input_buffer::reovim_stuffcharReadbuff(7, b);
                        input_buffer::reovim_stuffReadbuff(c"\"+p".as_ptr().cast(), b);
                    } else {
                        input_buffer::reovim_stuffcharReadbuff(121, b);
                        input_buffer::reovim_stuffcharReadbuff(
                            super::retired::reovim_mouse_keys[6],
                            b,
                        );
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
                            provider,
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
        let old = *wh.current_win();
        if !(*tab_clicks).is_null() {
            if *mouse_grid() <= 1
                && *mouse_row() == 0
                && load::<i32>(*wh.first_win(), crate::value::window::WIN_ROW) > 0
            {
                if is_drag {
                    if *in_tab_line {
                        control::reovim_move_tab_to_mouse(control_host);
                    }
                    return false;
                }
                if is_click && *wh.cmdwin_type() == 0 && *mouse_col() < *wh.columns() {
                    let def = (*tab_clicks).add(*mouse_col() as usize);
                    let tab = (*def).tab;
                    *in_tab_line = true;
                    match (*def).kind {
                        0 => {}
                        1 => {
                            if button != 1 {
                                if *modifiers & 0x60 == 0x20 {
                                    crate::value::window::eval_retired::end_visual_mode();
                                    crate::command::navigation::reovim_ex_new_tab(
                                        &raw const crate::command::ex_docmd_retired::reovim_ex_navigation_host,
                                    );
                                    crate::value::window::reovim_tabpage_move(
                                        if tab == 0 { 9999 } else { tab - 1 },
                                        wh,
                                    );
                                } else {
                                    crate::value::window::reovim_goto_tabpage(tab, wh);
                                    if *wh.current_win() != old {
                                        crate::value::window::eval_retired::end_visual_mode();
                                    }
                                }
                            } else {
                                control::reovim_mouse_tab_close(tab, control_host);
                            }
                        }
                        2 => control::reovim_mouse_tab_close(tab, control_host),
                        3 => click(*tab_clicks, *mouse_col(), button),
                        _ => {}
                    }
                }
                return true;
            } else if is_drag && *in_tab_line {
                control::reovim_move_tab_to_mouse(control_host);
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
            area = super::mouse_position(&mut mouse_pos);
            if area & (2 | 0x800 | 0x1000) == 0 && button == 2 && *modifiers & 6 == 0 {
                if !is_click {
                    return false;
                }
                return popup(button, area, mouse_pos) & 0x100 != 0;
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
        let mouse_visual = crate::ui::reovim_ui_mouse_has(
            118,
            (*crate::screen::retired::reovim_screen_host.messages()).ui(),
        );
        if *state & (1 | 0x10) != 0 && *modifiers & 6 == 0 {
            if button == 0 && mouse_visual {
                if is_click {
                    if *wh.visual_active() {
                        flags |= 0x10;
                    }
                } else {
                    flags |= 2;
                }
            } else if button == 2 && mouse_visual {
                if is_click && *wh.visual_active() {
                    let p = *position(v, *wh.current_win());
                    if less(p, *wh.visual()) {
                        start = p;
                        end = *wh.visual();
                    } else {
                        start = *wh.visual();
                        end = p;
                    }
                }
                flags |= 2 | 1;
            } else if button == 2 {
                flags |= 1;
            }
        }
        if !is_drag && !oap.is_null() && (*oap).operation != 0 {
            *got_click = false;
            (*oap).motion = 0;
        }
        if !is_click && !is_drag {
            flags |= 0x20;
        }
        let old_active = *wh.visual_active();
        let saved = *position(v, *wh.current_win());
        if !*wh.visual_active() || mouse_visual {
            flags = jump::reovim_jump_to_mouse(
                flags,
                if oap.is_null() {
                    ptr::null_mut()
                } else {
                    ptr::addr_of_mut!((*oap).inclusive)
                },
                button,
                jump_host,
            );
        }
        let moved = flags & 0x100 != 0;
        let winbar = flags & 0x800 != 0;
        let statuscol = flags & 0x1000 != 0;
        let status = flags & 2 != 0;
        let global = status && crate::value::window::reovim_global_stl_height(wh) > 0;
        let separator = flags & 4 != 0;
        if (winbar || status || statuscol) && is_click {
            let (mut g, mut r, mut col) = (*mouse_grid(), *mouse_row(), *mouse_col());
            let w = inner(&mut g, &mut r, &mut col);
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
                defs = load(*wh.current_win(), crate::value::window::WIN_STATUS_CLICK);
                col = *mouse_col();
            }
            if statuscol && load::<i32>(w, crate::value::abi_types::WIN_RIGHTLEFT) != 0 {
                col = load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH) - col - 1;
            }
            if (statuscol
                && col >= load::<usize>(w, crate::value::window::WIN_STATUSCOL_CLICK_SIZE) as i32)
                || (status
                    && col
                        >= load::<usize>(
                            if global { *wh.current_win() } else { w },
                            crate::value::window::WIN_STATUS_CLICK_SIZE,
                        ) as i32)
            {
                return false;
            }
            if !defs.is_null() {
                match (*defs.add(col as usize)).kind {
                    0 => {
                        if statuscol
                            && **mouse_model() == b'p'
                            && button == 2
                            && *modifiers & 6 == 0
                        {
                            popup(button, area, mouse_pos);
                        }
                    }
                    3 => click(defs, col, button),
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
        if *wh.current_win() != old && !oap.is_null() && (*oap).operation != 0 {
            super::retired::clearop(oap.cast());
        }
        if *modifiers == 0 && !is_drag && flags & (0x200 | 0x400) != 0 && button == 0 {
            super::retired::reovim_mouse_fold(*position(v, *wh.current_win()), flags & 0x400 != 0);
            if *wh.current_win() == old {
                *position(v, *wh.current_win()) = saved;
            }
        }
        if *wh.visual_active()
            && is_drag
            && crate::options::reovim_get_scrolloff_value(
                *wh.current_win(),
                crate::host_tables::option(),
            ) != 0
        {
            *dragging = if *mouse_row() == 0 { 2 } else { 1 };
        }
        if is_drag && *mouse_row() < 0 && !status {
            super::super::viewport::scroll::reovim_scroll_redraw(
                0,
                1,
                crate::host_tables::scroll(),
            );
            *mouse_row() = 0;
        }
        let mode = crate::input::state::state_hf::visual_mode().cast_mut();
        let old_mode = *mode;
        if start.line != 0 {
            if *modifiers & 8 != 0 {
                *mode = 22;
            }
            if *mode == 22 {
                let (mut left, mut right) = (0, 0);
                plines::reovim_getvcols(
                    *wh.current_win(),
                    &mut start,
                    &mut end,
                    &mut left,
                    &mut right,
                    crate::host_tables::plines(),
                );
                end.col = if load::<i32>(*wh.current_win(), crate::value::window::WIN_CURSWANT)
                    > (left + right) / 2
                {
                    left
                } else {
                    right
                };
                if (*position(v, *wh.current_win())).line >= (start.line + end.line) / 2 {
                    end.line = start.line;
                }
                start = *position(v, *wh.current_win());
                *position(v, *wh.current_win()) = end;
                jump::advance(v, *wh.current_win(), end.col);
                *wh.visual() = *position(v, *wh.current_win());
                *position(v, *wh.current_win()) = start;
            } else {
                let p = *position(v, *wh.current_win());
                *wh.visual() = if less(p, start) {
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
        } else if *state & 0x10 != 0 && *wh.visual_active() {
            input_buffer::reovim_stuffcharReadbuff(15, b);
        }
        if button == 1 {
            if regname == 0
                && crate::value::expression::evaluator::provider::reovim_provider_has(
                    provider,
                    c"clipboard".as_ptr().cast(),
                    false,
                )
            {
                regname = 42;
            }
            let mut reg = ptr::null_mut();
            if register::reovim_yank_register_mline(regname, &mut reg, registers) {
                if *past_bottom {
                    dir = 1;
                }
            } else if *past_eol {
                dir = 1;
            }
            let (c1, c2) = if fixindent {
                (if dir == -1 { 91 } else { 93 }, 112)
            } else {
                (if dir == 1 { 112 } else { 80 }, 0)
            };
            super::retired::prep_redo(regname, count, 0, c1, 0, c2, 0);
            if *crate::input::buffer::buffer_hf::restart_edit() != 0 {
                *paste_start = *position(v, *wh.current_win());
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
            && crate::storage::buffer::reovim_buffer_type(*wh.current_buf(), 2, buffer_types)
        {
            crate::command::ex_docmd_retired::do_cmdline_cmd(
                if load::<*mut c_void>(*wh.current_win(), crate::value::window::WIN_LLIST).is_null() {
                    c".cc"
                } else {
                    c".ll"
                }
                .as_ptr()
                .cast(),
            );
            *got_click = false;
        } else if *modifiers & 4 != 0
            || (load::<bool>(*wh.current_buf(), crate::value::window::BUFFER_HELP)
                && *modifiers & 0x60 == 0x20)
        {
            if *state & 0x10 != 0 {
                input_buffer::reovim_stuffcharReadbuff(15, b);
            }
            input_buffer::reovim_stuffcharReadbuff(29, b);
            *got_click = false;
        } else if *modifiers & 2 != 0 {
            if *state & 0x10 != 0
                || (*wh.visual_active() && *crate::input::buffer::buffer_hf::visual_select())
            {
                input_buffer::reovim_stuffcharReadbuff(15, b);
            }
            input_buffer::reovim_stuffcharReadbuff(if button == 0 { 42 } else { 35 }, b);
        } else if status || separator {
        } else if *modifiers & 0x60 != 0 && *state & (1 | 0x10) != 0 && mouse_visual {
            if is_click || !*wh.visual_active() {
                if *wh.visual_active() {
                    *original_cursor = *wh.visual();
                } else {
                    *wh.visual() = *position(v, *wh.current_win());
                    *original_cursor = *wh.visual();
                    *wh.visual_active() = true;
                    *wh.visual_reselect() = 1;
                    super::retired::may_start_select(111);
                    super::reovim_setmouse(mouse_host);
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
                    end = *position(v, *wh.current_win());
                    while matches!(character(&end), 9 | 32) {
                        crate::storage::memline::reovim_ml_increment(
                            &mut end,
                            crate::host_tables::memline(),
                        );
                    }
                    if !oap.is_null() {
                        (*oap).motion = 0;
                    }
                    if !oap.is_null()
                        && *mode == 118
                        && !word_character(character(&end))
                        && equal(*position(v, *wh.current_win()), *wh.visual())
                    {
                        matched = crate::search::patterns::reovim_findmatchlimit(
                            oap.cast(),
                            0,
                            0,
                            0,
                            search,
                        );
                    }
                    if !matched.is_null() {
                        *position(v, *wh.current_win()) = *matched;
                        if (*oap).motion == 1 {
                            *mode = 86;
                        } else if **(&raw const crate::startup::globals_retired::p_sel)
                            .cast::<*mut u8>()
                            == b'e'
                        {
                            if less(*position(v, *wh.current_win()), *wh.visual()) {
                                (*wh.visual()).col += 1;
                            } else {
                                (*position(v, *wh.current_win())).col += 1;
                            }
                        }
                    }
                }
                if matched.is_null() && (is_click || is_drag) {
                    if less(*position(v, *wh.current_win()), *original_cursor) {
                        super::word_start(position(v, *wh.current_win()));
                        super::word_end(wh.visual());
                    } else {
                        super::word_start(wh.visual());
                        let p = crate::storage::memline::reovim_ml_position(
                            position(v, *wh.current_win()),
                            crate::host_tables::memline(),
                        );
                        if **(&raw const crate::startup::globals_retired::p_sel).cast::<*mut u8>()
                            == b'e'
                            && *p != 0
                        {
                            (*position(v, *wh.current_win())).col +=
                                crate::grapheme::reovim_utfc_ptr2len(
                                    p,
                                    crate::value::mbyte::retired::utf_composinglike,
                                );
                        }
                        super::word_end(position(v, *wh.current_win()));
                    }
                }
                *field::<i32>(*wh.current_win(), crate::value::window::WIN_SET_CURSWANT) = 1;
            }
            if is_click {
                crate::screen::reovim_redraw_curbuf_later(
                    20,
                    (&raw const crate::screen::retired::reovim_screen_host),
                );
            }
        } else if *wh.visual_active() && !old_active {
            *mode = if *modifiers & 8 != 0 { 22 } else { 118 };
        }
        if (!*wh.visual_active() && old_active && *wh.mode_displayed())
            || (*wh.visual_active()
                && *showmode != 0
                && *wh.message_silent() == 0
                && (!old_active || *mode != old_mode))
        {
            *redraw_commandline = true;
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
    _h: *const Host,
) {
    unsafe { click(defs, col, button) }
}
/// # Safety
/// Position and menu/editor state obey the original synchronous popup contract.
pub unsafe extern "C" fn reovim_do_popup(
    button: i32,
    area: i32,
    pos: Position,
    _h: *const Host,
) -> i32 {
    unsafe { popup(button, area, pos) }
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
        let v = viewport();
        let wh = &*crate::host_tables::window();
        let arrow = &raw const crate::input::edit::retired::reovim_insert_arrow_host;
        let window_control = &raw const crate::value::window::retired::reovim_window_control_host;
        let buffer_types = (&raw const crate::storage::buffer_retired::reovim_storage_buffer_host)
            .cast::<crate::storage::buffer::Host>();
        let old = *wh.current_win();
        crate::input::edit::ui::reovim_undisplay_dollar(
            &raw const crate::input::edit::retired::reovim_insert_ui_host,
        );
        let mut pos = *position(v, *wh.current_win());
        if reovim_do_mouse(ptr::null_mut(), c, -1, 1, false, host) {
            let new = *wh.current_win();
            if *wh.current_win() != old
                && crate::value::window::control::reovim_win_valid(old, window_control)
            {
                *wh.current_win() = old;
                *wh.current_buf() = buffer(v, old);
                if crate::storage::buffer::reovim_buffer_type(*wh.current_buf(), 4, buffer_types) {
                    *field::<i32>(*wh.current_buf(), crate::value::window::BUF_PROMPT_INSERT) = 65;
                }
            }
            crate::input::edit::arrow::reovim_start_arrow(
                if *wh.current_win() == old {
                    &mut pos
                } else {
                    ptr::null_mut()
                },
                arrow,
            );
            if *wh.current_win() != new
                && crate::value::window::control::reovim_win_valid(new, window_control)
            {
                *wh.current_win() = new;
                *wh.current_buf() = buffer(v, new);
            }
            crate::input::edit::reovim_set_can_cindent(
                true,
                &raw const crate::input::edit::retired::reovim_edit_host,
            );
        }
        crate::screen::reovim_redraw_statuslines(
            (&raw const crate::screen::retired::reovim_screen_host),
        );
    }
}
