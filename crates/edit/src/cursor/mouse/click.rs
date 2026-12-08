//! Complete click/popup/selection control, with invocation-local borrowed callback arguments.
use super::*;
use crate::input::buffer::OperatorArguments;
use crate::{
    input::{buffer as input_buffer, register},
    value::{Payload, Value},
};
fn less(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn equal(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) == (b.line, b.col, b.extra)
}
pub unsafe fn click(defs: *mut crate::value::abi_types::ClickDefinition, col: i32, button: i32) {
    unsafe {
        let masks = reovim_base::editor_globals::mod_mask();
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
            (*def).function,
            4,
            args.as_mut_ptr(),
            &mut ret,
        );
        crate::value::control::reovim_value_clear_full(&mut ret);
        with_mouse_state(|s| s.got_click = false);
    }
}
/// Show the popup menu at the mouse position, optionally moving the cursor first.
pub fn popup(button: i32, area: i32, mut pos: Position) -> i32 {
    // SAFETY: Single-threaded editor runtime; mouse model, visual state, and menu upcalls are live.
    unsafe {
        let mut flags = 0;
        if core::ffi::CStr::from_ptr((*mouse_model()).cast()) == c"popup_setpos" {
            if *crate::value::window::host::visual_active() {
                if area != 1 {
                    flags = 0x10;
                } else {
                    let current =
                        *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        ));
                    let visual = *crate::value::window::host::visual();
                    let mode = reovim_base::editor_globals::visual_mode();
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
                            *crate::value::window::host::current_win(),
                            position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            )),
                            crate::value::window::host::visual(),
                            &mut left,
                            &mut right,
                        );
                        plines::reovim_getvcol(
                            *crate::value::window::host::current_win(),
                            &mut pos,
                            ptr::null_mut(),
                            ptr::addr_of_mut!(pos.col),
                            ptr::null_mut(),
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
            flags = jump::reovim_jump_to_mouse(flags, ptr::null_mut(), button);
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(
                if *crate::value::window::host::visual_active() {
                    20
                } else {
                    10
                },
            );
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
            crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        }
        crate::upcalls_l6_ui::reovim_upcall_l6u_menu_show_popupmenu(
            *crate::startup::globals_retired::State
                .get()
                .cast_const()
                .cast::<i32>(),
            *crate::value::window::host::visual_active(),
            *crate::input::buffer::buffer_hf::visual_select(),
            *crate::startup::globals_retired::finish_op
                .get()
                .cast_const()
                .cast::<bool>(),
        );
        with_mouse_state(|s| s.got_click = false);
        flags
    }
}
use crate::storage::memline::reovim_ml_position_char as character;
fn word_character(c: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf->b_chartab` is initialized.
    unsafe {
        crate::unicode::reovim_isword(
            c,
            field::<u64>(*crate::value::window::host::current_buf(), BUFFER_CHARTAB),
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
) -> bool {
    unsafe {
        let state = crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast::<i32>();
        let tab_clicks = crate::startup::globals_retired::tab_page_click_defs
            .get()
            .cast_const()
            .cast::<*mut crate::value::abi_types::ClickDefinition>();
        let provider =
            &raw const crate::value::expression::evaluator::funcs_retired::native::reovim_provider_host;
        let paste_start = crate::startup::globals_retired::where_paste_started
            .get()
            .cast::<Position>();
        let dragging = crate::startup::globals_retired::mouse_dragging
            .get()
            .cast::<i32>();
        let past_eol = crate::startup::globals_retired::mouse_past_eol
            .get()
            .cast_const()
            .cast::<bool>();
        let showmode = crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast::<i32>();
        let (mut button, mut is_click, mut is_drag);
        loop {
            is_click = false;
            is_drag = false;
            button = crate::keycodes::reovim_get_mouse_button(
                (c.wrapping_neg() as u32 >> 8 & 255) as i32,
                &mut is_click,
                &mut is_drag,
            );
            if is_drag
                && !reovim_base::editor_globals::key_stuffed()
                && input_buffer::reovim_vpeekc() != 0
            {
                let (g, r, col) = (
                    reovim_base::editor_globals::mouse_grid(),
                    reovim_base::editor_globals::mouse_row(),
                    reovim_base::editor_globals::mouse_col(),
                );
                let next = input_buffer::reovim_safe_vgetc();
                if c == next {
                    continue;
                }
                input_buffer::reovim_vungetc(next);
                reovim_base::editor_globals::set_mouse_grid(g);
                reovim_base::editor_globals::set_mouse_row(r);
                reovim_base::editor_globals::set_mouse_col(col);
            }
            break;
        }
        if c == super::retired::reovim_mouse_keys[5] {
            return false;
        }
        if with_mouse_state(|s| s.begin_click_or_release(is_click, is_drag)) == ClickGate::Ignore {
            return false;
        }
        if is_click && reovim_base::editor_globals::mod_mask() & 4 != 0 && button == 2 {
            if *state & 0x10 != 0 {
                input_buffer::reovim_stuffcharReadbuff(15);
            }
            if count > 1 {
                input_buffer::reovim_stuffnumReadbuff(count);
            }
            input_buffer::reovim_stuffcharReadbuff(20);
            with_mouse_state(|s| s.got_click = false);
            return false;
        }
        if reovim_base::editor_globals::mod_mask() & 4 != 0 && button != 0 {
            return false;
        }
        let model = **mouse_model() == b'p';
        if reovim_base::editor_globals::mod_mask() & (2 | 4 | 8 | 16) != 0
            && (!is_click || reovim_base::editor_globals::mod_mask() & 0x60 != 0 || button == 1)
            && !(reovim_base::editor_globals::mod_mask() & (2 | 8) != 0 && model && button == 0)
            && !(reovim_base::editor_globals::mod_mask() & 8 != 0 && !model && button == 2)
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
                if *crate::value::window::host::visual_active() {
                    if *crate::input::buffer::buffer_hf::visual_select() {
                        input_buffer::reovim_stuffcharReadbuff(7);
                        input_buffer::reovim_stuffReadbuff(c"\"+p".as_ptr().cast());
                    } else {
                        input_buffer::reovim_stuffcharReadbuff(121);
                        input_buffer::reovim_stuffcharReadbuff(
                            super::retired::reovim_mouse_keys[6],
                        );
                    }
                    return false;
                }
            } else if *state & 0x10 == 0 {
                return false;
            }
            if *state & 0x10 != 0 {
                if regname == 46 {
                    register::reovim_insert_reg(regname, ptr::null_mut(), true);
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
                        && !register::reovim_yank_register_mline(regname, &mut reg)
                    {
                        register::reovim_insert_reg(regname, reg, true);
                    } else {
                        register::put::reovim_do_put(regname, reg, -1, 1, i32::from(fixindent) | 2);
                        input_buffer::reovim_AppendCharToRedobuff(18);
                        input_buffer::reovim_AppendCharToRedobuff(if fixindent { 16 } else { 15 });
                        input_buffer::reovim_AppendCharToRedobuff(if regname == 0 {
                            34
                        } else {
                            regname
                        });
                    }
                }
                return false;
            }
        }
        let mut flags = if is_click { 0 } else { 1 | 4 };
        let old = *crate::value::window::host::current_win();
        if !(*tab_clicks).is_null() {
            if reovim_base::editor_globals::mouse_grid() <= 1
                && reovim_base::editor_globals::mouse_row() == 0
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::first_win(),
                )
                .read(reovim_state::typed_refs::win::ROW)
                    > 0
            {
                if is_drag {
                    if with_mouse_state(|s| s.in_tab_line) {
                        control::reovim_move_tab_to_mouse();
                    }
                    return false;
                }
                if is_click
                    && reovim_base::editor_globals::cmdwin_type() == 0
                    && reovim_base::editor_globals::mouse_col()
                        < *crate::value::window::host::columns()
                {
                    let def = (*tab_clicks).add(reovim_base::editor_globals::mouse_col() as usize);
                    let tab = (*def).tab;
                    with_mouse_state(|s| s.in_tab_line = true);
                    match (*def).kind {
                        0 => {}
                        1 => {
                            if button != 1 {
                                if reovim_base::editor_globals::mod_mask() & 0x60 == 0x20 {
                                    crate::value::window::eval_retired::end_visual_mode();
                                    crate::command::navigation::reovim_ex_new_tab();
                                    crate::value::window::reovim_tabpage_move(if tab == 0 {
                                        9999
                                    } else {
                                        tab - 1
                                    });
                                } else {
                                    crate::value::window::reovim_goto_tabpage(tab);
                                    if *crate::value::window::host::current_win() != old {
                                        crate::value::window::eval_retired::end_visual_mode();
                                    }
                                }
                            } else {
                                control::reovim_mouse_tab_close(tab);
                            }
                        }
                        2 => control::reovim_mouse_tab_close(tab),
                        3 => click(
                            *tab_clicks,
                            reovim_base::editor_globals::mouse_col(),
                            button,
                        ),
                        _ => {}
                    }
                }
                return true;
            } else if is_drag && with_mouse_state(|s| s.in_tab_line) {
                control::reovim_move_tab_to_mouse();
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
            if area & (2 | 0x800 | 0x1000) == 0
                && button == 2
                && reovim_base::editor_globals::mod_mask() & 6 == 0
            {
                if !is_click {
                    return false;
                }
                return popup(button, area, mouse_pos) & 0x100 != 0;
            }
            if area & (2 | 0x800 | 0x1000) == 0
                && button == 0
                && reovim_base::editor_globals::mod_mask() & (2 | 8) != 0
            {
                button = 2;
                reovim_base::editor_globals::set_mod_mask(
                    reovim_base::editor_globals::mod_mask() & !2,
                );
            }
        }
        let mut end = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut start = end;
        let mouse_visual = crate::upcalls_l6_ui::reovim_upcall_l6u_mouse_has(118);
        if *state & (1 | 0x10) != 0 && reovim_base::editor_globals::mod_mask() & 6 == 0 {
            if button == 0 && mouse_visual {
                if is_click {
                    if *crate::value::window::host::visual_active() {
                        flags |= 0x10;
                    }
                } else {
                    flags |= 2;
                }
            } else if button == 2 && mouse_visual {
                if is_click && *crate::value::window::host::visual_active() {
                    let p = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    ));
                    if less(p, *crate::value::window::host::visual()) {
                        start = p;
                        end = *crate::value::window::host::visual();
                    } else {
                        start = *crate::value::window::host::visual();
                        end = p;
                    }
                }
                flags |= 2 | 1;
            } else if button == 2 {
                flags |= 1;
            }
        }
        if !is_drag && !oap.is_null() && (*oap).operation != 0 {
            with_mouse_state(|s| s.got_click = false);
            (*oap).motion = 0;
        }
        if !is_click && !is_drag {
            flags |= 0x20;
        }
        let old_active = *crate::value::window::host::visual_active();
        let saved = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        ));
        if !*crate::value::window::host::visual_active() || mouse_visual {
            flags = jump::reovim_jump_to_mouse(
                flags,
                if oap.is_null() {
                    ptr::null_mut()
                } else {
                    ptr::addr_of_mut!((*oap).inclusive)
                },
                button,
            );
        }
        let moved = flags & 0x100 != 0;
        let winbar = flags & 0x800 != 0;
        let statuscol = flags & 0x1000 != 0;
        let status = flags & 2 != 0;
        let global = status && crate::value::window::reovim_global_stl_height() > 0;
        let separator = flags & 4 != 0;
        if (winbar || status || statuscol) && is_click {
            let (mut g, mut r, mut col) = (
                reovim_base::editor_globals::mouse_grid(),
                reovim_base::editor_globals::mouse_row(),
                reovim_base::editor_globals::mouse_col(),
            );
            let w = inner(&mut g, &mut r, &mut col);
            if w.is_null() {
                return false;
            }
            let mut defs = load::<*mut crate::value::abi_types::ClickDefinition>(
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
                defs = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::STATUS_CLICK)
                .cast();
                col = reovim_base::editor_globals::mouse_col();
            }
            if statuscol
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::RIGHTLEFT)
                    != 0
            {
                col = reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    - col
                    - 1;
            }
            if (statuscol
                && col
                    >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .read(reovim_state::typed_refs::win::STATUSCOL_CLICK_SIZE)
                        as i32)
                || (status
                    && col
                        >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(if global {
                            *crate::value::window::host::current_win()
                        } else {
                            w
                        })
                        .read(reovim_state::typed_refs::win::STATUS_CLICK_SIZE)
                            as i32)
            {
                return false;
            }
            if !defs.is_null() {
                match (*defs.add(col as usize)).kind {
                    0 => {
                        if statuscol
                            && **mouse_model() == b'p'
                            && button == 2
                            && reovim_base::editor_globals::mod_mask() & 6 == 0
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
        if *crate::value::window::host::current_win() != old
            && !oap.is_null()
            && (*oap).operation != 0
        {
            super::retired::clearop(oap.cast());
        }
        if reovim_base::editor_globals::mod_mask() == 0
            && !is_drag
            && flags & (0x200 | 0x400) != 0
            && button == 0
        {
            super::retired::reovim_mouse_fold(
                *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )),
                flags & 0x400 != 0,
            );
            if *crate::value::window::host::current_win() == old {
                *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )) = saved;
            }
        }
        if *crate::value::window::host::visual_active()
            && is_drag
            && crate::options::reovim_get_scrolloff_value(*crate::value::window::host::current_win())
                != 0
        {
            *dragging = if reovim_base::editor_globals::mouse_row() == 0 {
                2
            } else {
                1
            };
        }
        if is_drag && reovim_base::editor_globals::mouse_row() < 0 && !status {
            super::super::viewport::scroll::reovim_scroll_redraw(0, 1);
            reovim_base::editor_globals::set_mouse_row(0);
        }
        let old_mode = reovim_base::editor_globals::visual_mode();
        if start.line != 0 {
            if reovim_base::editor_globals::mod_mask() & 8 != 0 {
                reovim_base::editor_globals::set_visual_mode(22);
            }
            if reovim_base::editor_globals::visual_mode() == 22 {
                let (mut left, mut right) = (0, 0);
                plines::reovim_getvcols(
                    *crate::value::window::host::current_win(),
                    &mut start,
                    &mut end,
                    &mut left,
                    &mut right,
                );
                end.col = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::CURSWANT)
                    > (left + right) / 2
                {
                    left
                } else {
                    right
                };
                if (*position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )))
                .line
                    >= (start.line + end.line) / 2
                {
                    end.line = start.line;
                }
                start = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                ));
                *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )) = end;
                jump::advance(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    ),
                    end.col,
                );
                *crate::value::window::host::visual() =
                    *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    ));
                *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )) = start;
            } else {
                let p = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                ));
                *crate::value::window::host::visual() = if less(p, start) {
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
        } else if *state & 0x10 != 0 && *crate::value::window::host::visual_active() {
            input_buffer::reovim_stuffcharReadbuff(15);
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
            if register::reovim_yank_register_mline(regname, &mut reg) {
                if reovim_base::editor_globals::mouse_past_bottom() {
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
            if reovim_base::editor_globals::restart_edit() != 0 {
                *paste_start = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                ));
            }
            register::put::reovim_do_put(regname, reg, dir, count, i32::from(fixindent) | 2);
        } else if (reovim_base::editor_globals::mod_mask() & 4 != 0
            || reovim_base::editor_globals::mod_mask() & 0x60 == 0x20)
            && crate::storage::buffer::reovim_buffer_type(
                *crate::value::window::host::current_buf(),
                2,
            )
        {
            crate::command::ex_docmd_retired::do_cmdline_cmd(
                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::LLIST_REF)
                .is_null()
                {
                    c".cc"
                } else {
                    c".ll"
                }
                .as_ptr()
                .cast(),
            );
            with_mouse_state(|s| s.got_click = false);
        } else if reovim_base::editor_globals::mod_mask() & 4 != 0
            || (reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .read(reovim_state::typed_refs::buf::HELP)
                && reovim_base::editor_globals::mod_mask() & 0x60 == 0x20)
        {
            if *state & 0x10 != 0 {
                input_buffer::reovim_stuffcharReadbuff(15);
            }
            input_buffer::reovim_stuffcharReadbuff(29);
            with_mouse_state(|s| s.got_click = false);
        } else if reovim_base::editor_globals::mod_mask() & 2 != 0 {
            if *state & 0x10 != 0
                || (*crate::value::window::host::visual_active()
                    && *crate::input::buffer::buffer_hf::visual_select())
            {
                input_buffer::reovim_stuffcharReadbuff(15);
            }
            input_buffer::reovim_stuffcharReadbuff(if button == 0 { 42 } else { 35 });
        } else if status || separator {
        } else if reovim_base::editor_globals::mod_mask() & 0x60 != 0
            && *state & (1 | 0x10) != 0
            && mouse_visual
        {
            if is_click || !*crate::value::window::host::visual_active() {
                if *crate::value::window::host::visual_active() {
                    let vis = *crate::value::window::host::visual();
                    with_mouse_state(|s| s.original_cursor = vis);
                } else {
                    let vis = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    ));
                    *crate::value::window::host::visual() = vis;
                    with_mouse_state(|s| s.original_cursor = vis);
                    *crate::value::window::host::visual_active() = true;
                    reovim_base::editor_globals::set_visual_reselect(1);
                    super::retired::may_start_select(111);
                    super::reovim_setmouse();
                }
                match reovim_base::editor_globals::mod_mask() & 0x60 {
                    0x20 => reovim_base::editor_globals::set_visual_mode(
                        if reovim_base::editor_globals::mod_mask() & 8 != 0 {
                            22
                        } else {
                            118
                        },
                    ),
                    0x40 => reovim_base::editor_globals::set_visual_mode(86),
                    0x60 => reovim_base::editor_globals::set_visual_mode(22),
                    _ => {}
                }
            }
            if reovim_base::editor_globals::mod_mask() & 0x60 == 0x20 {
                let mut matched = ptr::null_mut();
                if is_click {
                    end = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    ));
                    while matches!(character(&end), 9 | 32) {
                        crate::storage::memline::reovim_ml_increment(&mut end);
                    }
                    if !oap.is_null() {
                        (*oap).motion = 0;
                    }
                    if !oap.is_null()
                        && reovim_base::editor_globals::visual_mode() == 118
                        && !word_character(character(&end))
                        && equal(
                            *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            )),
                            *crate::value::window::host::visual(),
                        )
                    {
                        matched =
                            crate::search::patterns::reovim_findmatchlimit(oap.cast(), 0, 0, 0);
                    }
                    if !matched.is_null() {
                        *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )) = *matched;
                        if (*oap).motion == 1 {
                            reovim_base::editor_globals::set_visual_mode(86);
                        } else if **crate::startup::globals_retired::p_sel
                            .get()
                            .cast_const()
                            .cast::<*mut u8>()
                            == b'e'
                        {
                            if less(
                                *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                    *crate::value::window::host::current_win(),
                                )),
                                *crate::value::window::host::visual(),
                            ) {
                                (*crate::value::window::host::visual()).col += 1;
                            } else {
                                (*position(
                                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                        *crate::value::window::host::current_win(),
                                    ),
                                ))
                                .col += 1;
                            }
                        }
                    }
                }
                if matched.is_null() && (is_click || is_drag) {
                    if less(
                        *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )),
                        with_mouse_state(|s| s.original_cursor),
                    ) {
                        super::word_start(&mut *position(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            ),
                        ));
                        super::word_end(&mut *crate::value::window::host::visual());
                    } else {
                        super::word_start(&mut *crate::value::window::host::visual());
                        let p = crate::storage::memline::reovim_ml_position(position(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            ),
                        ));
                        if **crate::startup::globals_retired::p_sel
                            .get()
                            .cast_const()
                            .cast::<*mut u8>()
                            == b'e'
                            && *p != 0
                        {
                            (*position(
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                    *crate::value::window::host::current_win(),
                                ),
                            ))
                            .col += crate::grapheme::reovim_utfc_ptr2len(
                                p,
                                crate::value::mbyte::retired::utf_composinglike,
                            );
                        }
                        super::word_end(&mut *position(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                *crate::value::window::host::current_win(),
                            ),
                        ));
                    }
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
            }
            if is_click {
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
            }
        } else if *crate::value::window::host::visual_active() && !old_active {
            reovim_base::editor_globals::set_visual_mode(
                if reovim_base::editor_globals::mod_mask() & 8 != 0 {
                    22
                } else {
                    118
                },
            );
        }
        if (!*crate::value::window::host::visual_active()
            && old_active
            && reovim_base::editor_globals::mode_displayed())
            || (*crate::value::window::host::visual_active()
                && *showmode != 0
                && reovim_base::editor_globals::msg_silent() == 0
                && (!old_active || reovim_base::editor_globals::visual_mode() != old_mode))
        {
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
        moved
    }
}
/// # Safety
/// Click definitions and callback names are live until synchronous dispatch starts.
pub use click as reovim_call_click_def_func;
/// # Safety
/// Position and menu/editor state obey the original synchronous popup contract.
pub use popup as reovim_do_popup;
/// Handle a Normal/Visual-mode mouse command.
pub fn reovim_nv_mouse(cap: &mut control::Command) {
    // SAFETY: Normal-mode `Command::operator` points to a live `OperatorArguments`.
    unsafe {
        reovim_do_mouse(cap.operator, cap.character, -1, cap.count_one, false);
    }
}
/// Handle a mouse click/drag/release in Insert mode.
pub fn reovim_ins_mouse(c: i32) {
    // SAFETY: Single-threaded editor runtime; window validity and insert arrow state are live.
    unsafe {
        let old = *crate::value::window::host::current_win();
        crate::input::edit::ui::reovim_undisplay_dollar();
        let mut pos = *position(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        ));
        if reovim_do_mouse(ptr::null_mut(), c, -1, 1, false) {
            let new = *crate::value::window::host::current_win();
            if *crate::value::window::host::current_win() != old
                && crate::value::window::control::reovim_win_valid(old)
            {
                *crate::value::window::host::current_win() = old;
                *crate::value::window::host::current_buf() =
                    buffer(reovim_state::typed_refs::WindowRef::from_raw_unchecked(old));
                if crate::storage::buffer::reovim_buffer_type(
                    *crate::value::window::host::current_buf(),
                    4,
                ) {
                    *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::value::window::host::current_buf(),
                    )
                    .field(reovim_state::typed_refs::buf::PROMPT_INSERT) = 65;
                }
            }
            crate::input::edit::arrow::reovim_start_arrow(
                if *crate::value::window::host::current_win() == old {
                    &mut pos
                } else {
                    ptr::null_mut()
                },
            );
            if *crate::value::window::host::current_win() != new
                && crate::value::window::control::reovim_win_valid(new)
            {
                *crate::value::window::host::current_win() = new;
                *crate::value::window::host::current_buf() =
                    buffer(reovim_state::typed_refs::WindowRef::from_raw_unchecked(new));
            }
            crate::input::edit::reovim_set_can_cindent(true);
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
    }
}
