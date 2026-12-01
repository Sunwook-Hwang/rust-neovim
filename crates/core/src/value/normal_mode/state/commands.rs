//! Read additional Normal keys, dispatch the command and finish any pending operator.
use super::*;

unsafe fn read_composing(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        let m = &*h.messages();
        let b = &*crate::input::state::state_hf::buffers();
        *crate::input::buffer::buffer_hf::no_mapping() -= 1;
        let mut state = 0;
        let mut previous = (*s).ca.next;
        loop {
            (*s).c = buffer::reovim_vpeekc(b);
            if (*s).c <= 0 {
                break;
            }
            if (*s).c < 256 {
                let c = buffer::reovim_vpeekc(b);
                if !(0..256).contains(&c)
                    || crate::value::mbyte::retired::utf8len_tab_zero[c as usize] <= 1
                {
                    break;
                }
            }
            (*s).c = buffer::reovim_plain_vgetc(b);
            if !crate::grapheme::reovim_iscomposing(
                previous,
                (*s).c,
                &mut state,
                m.breaks(),
                *m.arabic() != 0 && *m.bidi() == 0,
            ) {
                buffer::reovim_vungetc((*s).c, b);
                break;
            }
            let ca = &mut (*s).ca;
            if ca.composing_length == 0 {
                ca.composing_length =
                    crate::unicode::reovim_utf_char2bytes(ca.next, ca.composing.as_mut_ptr());
            }
            if ca.composing_length + crate::text_unicode::reovim_text_charlen((*s).c)
                < ca.composing.len() as i32
            {
                ca.composing_length += crate::unicode::reovim_utf_char2bytes(
                    (*s).c,
                    ca.composing.as_mut_ptr().add(ca.composing_length as usize),
                );
            }
            previous = (*s).c;
        }
        (*s).ca.composing[(*s).ca.composing_length as usize] = 0;
        *crate::input::buffer::buffer_hf::no_mapping() += 1;
        *h.no_undo_sync() += 1;
        buffer::reovim_gotchars_ignore(b);
        *h.no_undo_sync() -= 1;
    }
}

unsafe fn normal_get_additional_char(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        let b = &*crate::input::state::state_hf::buffers();
        let _reader = &*crate::input::buffer::buffer_hf::reader();
        let m = &*h.messages();
        *crate::input::buffer::buffer_hf::no_mapping() += 1;
        *crate::input::buffer::buffer_hf::allow_keys() += 1;
        *h.did_cursorhold() = true;
        let g = (*s).ca.character == i32::from(b'g');
        let mut replace = (*s).ca.character == i32::from(b'r');
        let mut literal = false;
        let mut key = &raw mut (*s).ca.next;
        if g {
            (*s).ca.next = crate::input::reader::language(
                buffer::reovim_plain_vgetc(b),
                true,
                &*crate::input::reader::rh_hf::mapping(),
            );
            (*s).need_flushbuf |= showcmd::add_to_showcmd(h, (*s).ca.next);
            if matches!(u8::try_from((*s).ca.next), Ok(b'r' | b'\'' | b'`' | 28)) {
                key = &raw mut (*s).ca.extra;
                replace = (*s).ca.next == i32::from(b'r');
                literal = !replace;
            } else {
                key = ptr::null_mut();
            }
        }
        let lang = replace || (*h.commands().add((*s).idx as usize)).flags & 8 != 0;
        if !key.is_null() {
            if replace {
                *h.state() = 0x110;
                crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape_no_check_conceal();
            }
            let mapped = lang && load::<i64>(*h.current_buf(), 7840_usize) == 1;
            if mapped {
                *crate::input::buffer::buffer_hf::no_mapping() -= 1;
                *crate::input::buffer::buffer_hf::allow_keys() -= 1;
                *h.state() = if replace { 0x120 } else { 0x20 };
            }
            *key = buffer::reovim_plain_vgetc(b);
            if mapped {
                *crate::input::buffer::buffer_hf::no_mapping() += 1;
                *crate::input::buffer::buffer_hf::allow_keys() += 1;
            }
            *h.state() = 0x1001;
            (*s).need_flushbuf |= showcmd::add_to_showcmd(h, *key);
            if !literal {
                if *key == 11 && ((*h.commands().add((*s).idx as usize)).flags & 8 != 0 || g) {
                    let w = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                        .cast::<crate::value::window::WindowHost>();
                    if !core::ffi::CStr::from_ptr((*w.buffer_cpoptions()).cast())
                        .to_bytes()
                        .contains(&b'D')
                    {
                        (*s).c = crate::input::digraph::reovim_get_digraph(false);
                        if (*s).c > 0 {
                            *key = (*s).c;
                            showcmd::del_from_showcmd(h, 3);
                            (*s).need_flushbuf |= showcmd::add_to_showcmd(h, *key);
                        }
                    }
                }
                *key = crate::input::reader::language(
                    *key,
                    !lang,
                    &*crate::input::reader::rh_hf::mapping(),
                );
            }
            if g && (*s).ca.next == 28 && matches!((*s).ca.extra, 7 | 14) {
                (*s).ca.character = 28;
                (*s).ca.next = (*s).ca.extra;
                refresh_index(h, s);
            } else if (*s).ca.character == i32::from(b'g') && matches!((*s).ca.next, 110 | 78) {
                (*(*s).ca.operator).operation =
                    crate::value::operators::reovim_get_op_type(*key, 0, h.ops());
            } else if *key == 28 {
                let mut wait = if *crate::input::reader::rh_hf::terminal_timeout_length() >= 0 {
                    *crate::input::reader::rh_hf::terminal_timeout_length()
                } else {
                    *crate::input::reader::rh_hf::timeout_length()
                } as i32;
                loop {
                    (*s).c = buffer::reovim_vpeekc(b);
                    if (*s).c > 0 || wait <= 0 {
                        break;
                    }
                    crate::command::lifecycle::reovim_cmd_sleep(
                        i64::from(wait.min(50)),
                        false,
                        m.sleep_host(),
                    );
                    wait -= 50;
                }
                if (*s).c > 0 {
                    (*s).c = buffer::reovim_plain_vgetc(b);
                    if matches!((*s).c, 7 | 14) {
                        (*s).ca.character = 28;
                        (*s).ca.next = (*s).c;
                        refresh_index(h, s);
                    } else {
                        buffer::reovim_vungetc((*s).c, b);
                    }
                }
            }
            if lang {
                read_composing(h, s);
            }
        }
        *crate::input::buffer::buffer_hf::no_mapping() -= 1;
        *crate::input::buffer::buffer_hf::allow_keys() -= 1;
    }
}
export!(reovim_normal_get_additional_char,normal_get_additional_char,(s:*mut NormalState)->());

unsafe fn reset_register(h: &NormalHost) {
    unsafe {
        let reg =
            crate::input::register::reovim_get_default_register_name((*h.messages()).registers());
        crate::value::normal_mode::retired::set_reg_var(reg);
    }
}

unsafe fn normal_finish_command(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        let m = &*h.messages();
        let w = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<crate::value::window::WindowHost>();
        let viewport = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        let mut visual_op = false;
        if !(*s).command_finished {
            if !*h.finish_op()
                && (*s).oa.operation == OP_NOP
                && ((*s).idx < 0 || (*h.commands().add((*s).idx as usize)).flags & 0x100 == 0)
            {
                clearop(h, (&raw mut (*s).oa).cast());
                reset_register(h);
            }
            if (*s).old_mapped_len > 0 {
                (*s).old_mapped_len =
                    buffer::reovim_typebuf_maplen(crate::input::state::state_hf::buffers());
            }
            if (*s).ca.character != *h.keys().add(K_IGNORE)
                && (*s).ca.character != *h.showcmd_ignored().add(4)
            {
                visual_op = *h.visual_active() && !matches!((*s).oa.operation, OP_NOP | 10);
                crate::value::operators::reovim_do_pending_operator(
                    (&raw mut (*s).ca).cast(),
                    (*s).old_col,
                    false,
                    h.ops(),
                );
            }
            if normal_need_redraw_mode_message(h, s) {
                normal_redraw_mode_message(h, s);
            }
        }
        *m.nowait() = false;
        if *h.finish_op() || visual_op {
            reset_register(h);
        }
        let finished = *h.finish_op();
        if (*s).oa.operation == OP_NOP {
            *h.finish_op() = false;
            crate::value::normal_mode::retired::may_trigger_modechanged();
        }
        if finished
            || (*s).ca.character == i32::from(b'r')
            || ((*s).ca.character == i32::from(b'g') && (*s).ca.next == i32::from(b'r'))
        {
            crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        }
        if (*s).oa.operation == OP_NOP
            && (*s).oa.register == 0
            && (*s).ca.character != crate::input::state::EVENT_KEY
        {
            showcmd::clear_showcmd(h);
        }
        crate::value::marks::reovim_checkpcmark(w.marks_host());
        crate::allocation::reovim_xfree((*s).ca.search.cast(), m.allocation());
        crate::value::mbyte::reovim_mb_check_adjust_col(*h.current_win(), m.mbyte());
        if (*s).toplevel && load::<i32>(*h.current_win(), crate::value::window::WIN_SCROLLBIND) != 0
        {
            crate::cursor::viewport::reovim_validate_cursor(*h.current_win(), viewport);
            scrollbind::do_check_scrollbind(h, true);
        }
        if (*s).toplevel && load::<i32>(*h.current_win(), crate::value::window::WIN_CURSORBIND) != 0
        {
            crate::cursor::viewport::reovim_validate_cursor(*h.current_win(), viewport);
            crate::cursor::viewport::scroll::reovim_do_check_cursorbind(
                crate::host_tables::scroll(),
            );
        }
        let resume_edit =
            || *h.restart_edit() != 0 && !*h.visual_active() && (*s).old_mapped_len == 0;
        if (*s).oa.operation == OP_NOP
            && (resume_edit() || *h.restart_visual_select() == 1)
            && (*s).ca.result & CA_COMMAND_BUSY == 0
            && crate::value::normal_mode::retired::callbacks::stuff_is_empty()
            && (*s).oa.register == 0
        {
            if *h.restart_visual_select() == 1 {
                *h.visual_select() = true;
                *h.visual_select_reg() = 0;
                crate::value::normal_mode::retired::may_trigger_modechanged();
                crate::value::normal_mode::retired::callbacks::show_mode();
                *h.restart_visual_select() = 0;
            }
            if resume_edit() {
                crate::value::normal_mode::retired::edit(*h.restart_edit(), false, 1);
            }
        }
        if *h.restart_visual_select() == 2 {
            *h.restart_visual_select() = 1;
        }
        *h.opcount() = (*s).ca.operator_count;
    }
}
export!(reovim_normal_finish_command,normal_finish_command,(s:*mut NormalState)->());

unsafe fn dispatch_command(h: &NormalHost, s: *mut NormalState) -> bool {
    unsafe {
        let m = &*h.messages();
        let _b = &*crate::input::state::state_hf::buffers();
        let oa = (&raw mut (*s).oa).cast();
        if (*s).idx < 0 {
            clearopbeep(h, oa);
            return false;
        }
        if (*h.commands().add((*s).idx as usize)).flags & 0x200 != 0
            && check_text_or_curbuf_locked(h, oa)
        {
            return false;
        }
        if *h.visual_active() && normal_handle_special_visual_command(h, s) {
            return false;
        }
        if load::<i32>(*h.current_win(), crate::value::abi_types::WIN_RIGHTLEFT) != 0
            && *crate::input::buffer::buffer_hf::key_typed()
            && *crate::input::buffer::buffer_hf::key_stuffed() == 0
            && (*h.commands().add((*s).idx as usize)).flags & 0x80 != 0
        {
            normal_invert_horizontal(h, s);
        }
        if normal_need_additional_char(h, s) {
            normal_get_additional_char(h, s);
        }
        if (*s).need_flushbuf {
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        }
        if (*s).ca.character != *h.keys().add(K_IGNORE)
            && (*s).ca.character != crate::input::state::EVENT_KEY
        {
            *h.did_cursorhold() = false;
        }
        *h.state() = 1;
        if (*s).ca.next == 27 || (*s).ca.extra == 27 {
            clearop(h, oa);
            return false;
        }
        if (*s).ca.character != *h.keys().add(K_IGNORE) {
            *m.did_out() = false;
            *m.column() = 0;
        }
        (*s).old_pos = *cursor(h);
        if !*h.visual_active() && *h.start_selection_keys() {
            let flags = (*h.commands().add((*s).idx as usize)).flags;
            if flags & NV_SS != 0 {
                start_selection(h);
                unshift_special(h, (&raw mut (*s).ca).cast());
                refresh_index(h, s);
            } else if flags & NV_SSS != 0 && *h.mod_mask() & MOD_MASK_SHIFT != 0 {
                start_selection(h);
                *h.mod_mask() &= !MOD_MASK_SHIFT;
            }
        }
        let command = &*h.commands().add((*s).idx as usize);
        (*s).ca.argument = i32::from(command.argument);
        (command.handler)((&raw mut (*s).ca).cast());
        true
    }
}

pub(super) unsafe fn normal_execute(h: &NormalHost, state: *mut VimState, key: i32) -> i32 {
    unsafe {
        let s = state.cast::<NormalState>();
        let b = &*crate::input::state::state_hf::buffers();
        let m = &*h.messages();
        (*s).command_finished = false;
        (*s).ctrl_w = false;
        (*s).old_col = load(*h.current_win(), 148_usize);
        (*s).c = crate::input::reader::language(
            key,
            crate::input::state::reovim_get_real_state(h.input_state()) != 0x40,
            &*crate::input::reader::rh_hf::mapping(),
        );
        if *h.restart_edit() == 0 {
            (*s).old_mapped_len = 0;
        } else if (*s).old_mapped_len != 0
            || (*h.visual_active() && (*s).mapped_len == 0 && buffer::reovim_typebuf_maplen(b) > 0)
        {
            (*s).old_mapped_len = buffer::reovim_typebuf_maplen(b);
        }
        if (*s).c == 0 {
            (*s).c = crate::value::normal_mode::ZERO_KEY as i32;
        }
        if *h.visual_active()
            && *h.visual_select()
            && (crate::options::retired::vim_isprintc((*s).c)
                || matches!((*s).c, 10 | 13)
                || (*s).c == crate::value::normal_mode::KEYPAD_ENTER as i32)
        {
            let len = buffer::reovim_ins_char_typebuf(
                *crate::input::buffer::buffer_hf::original_character(),
                *crate::input::buffer::buffer_hf::original_modifiers(),
                true,
                b,
            );
            if *crate::input::buffer::buffer_hf::key_typed() {
                buffer::reovim_ungetchars(len, b);
            }
            (*s).c = i32::from(if *h.restart_edit() != 0 { b'd' } else { b'c' });
            *m.nowait() = true;
            (*s).old_mapped_len = 0;
        }
        (*s).need_flushbuf = showcmd::add_to_showcmd(h, (*s).c);
        while normal_get_command_count(h, s) {}
        let ca = &mut (*s).ca;
        if (*s).c == crate::input::state::EVENT_KEY {
            (*s).oa.previous_operator_count = ca.operator_count;
            (*s).oa.previous_count = ca.count;
        } else if ca.operator_count != 0 {
            ca.count = if ca.count == 0 {
                ca.operator_count
            } else if ca.operator_count >= 999_999_999 / ca.count {
                999_999_999
            } else {
                ca.count * ca.operator_count
            };
        }
        ca.operator_count = ca.count;
        ca.count_one = if ca.count == 0 { 1 } else { ca.count };
        if (*s).toplevel && buffer::reovim_readbuf1_empty(b) {
            crate::value::normal_mode::retired::set_vcount(
                i64::from(ca.count),
                i64::from(ca.count_one),
                (*s).set_prevcount,
            );
        }
        if (*s).ctrl_w {
            ca.next = (*s).c;
            ca.character = 23;
        } else {
            ca.character = (*s).c;
        }
        refresh_index(h, s);
        if !dispatch_command(h, s) {
            (*s).command_finished = true;
        }
        normal_finish_command(h, s);
        1
    }
}
export!(reovim_normal_execute,normal_execute,(state:*mut VimState,key:i32)->i32);
