//! Read additional Normal keys, dispatch the command and finish any pending operator.
use super::*;

fn read_composing(s: &mut NormalState) {
    // SAFETY: Single-threaded editor runtime; typebuf, arabic/bidi globals, and UTF-8 tables
    // are initialized, and `s.ca.composing` bounds are checked before writing.
    unsafe {
        *crate::input::buffer::buffer_hf::no_mapping() -= 1;
        let mut state = 0;
        let mut previous = s.ca.next;
        loop {
            s.c = buffer::reovim_vpeekc();
            if s.c <= 0 {
                break;
            }
            if s.c < 256 {
                let c = buffer::reovim_vpeekc();
                if !(0..256).contains(&c)
                    || crate::value::mbyte::retired::utf8len_tab_zero[c as usize] <= 1
                {
                    break;
                }
            }
            s.c = buffer::reovim_plain_vgetc();
            if !crate::grapheme::reovim_iscomposing(
                previous,
                s.c,
                &mut state,
                crate::message::host::breaks(),
                *crate::message::host::arabic() != 0 && *crate::message::host::bidi() == 0,
            ) {
                buffer::reovim_vungetc(s.c);
                break;
            }
            let ca = &mut s.ca;
            if ca.composing_length == 0 {
                ca.composing_length =
                    crate::unicode::reovim_utf_char2bytes(ca.next, ca.composing.as_mut_ptr());
            }
            if ca.composing_length + crate::text_unicode::reovim_text_charlen(s.c)
                < ca.composing.len() as i32
            {
                ca.composing_length += crate::unicode::reovim_utf_char2bytes(
                    s.c,
                    ca.composing.as_mut_ptr().add(ca.composing_length as usize),
                );
            }
            previous = s.c;
        }
        s.ca.composing[s.ca.composing_length as usize] = 0;
        *crate::input::buffer::buffer_hf::no_mapping() += 1;
        reovim_base::editor_globals::set_no_u_sync(reovim_base::editor_globals::no_u_sync() + 1);
        buffer::reovim_gotchars_ignore();
        reovim_base::editor_globals::set_no_u_sync(reovim_base::editor_globals::no_u_sync() - 1);
    }
}

fn normal_get_additional_char(s: &mut NormalState) {
    // SAFETY: Single-threaded editor runtime; mapping globals, `NV_CMDS` at `s.idx`,
    // `curbuf`, and input buffers are initialized.
    unsafe {
        *crate::input::buffer::buffer_hf::no_mapping() += 1;
        *crate::input::buffer::buffer_hf::allow_keys() += 1;
        *crate::value::normal_mode::host::did_cursorhold() = true;
        let g = s.ca.character == i32::from(b'g');
        let mut replace = s.ca.character == i32::from(b'r');
        let mut literal = false;
        let mut key = &raw mut s.ca.next;
        if g {
            s.ca.next = crate::input::reader::language(buffer::reovim_plain_vgetc(), true);
            s.need_flushbuf |= showcmd::add_to_showcmd(s.ca.next);
            if matches!(u8::try_from(s.ca.next), Ok(b'r' | b'\'' | b'`' | 28)) {
                key = &raw mut s.ca.extra;
                replace = s.ca.next == i32::from(b'r');
                literal = !replace;
            } else {
                key = ptr::null_mut();
            }
        }
        let lang = replace
            || (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags & 8 != 0;
        if !key.is_null() {
            if replace {
                *crate::value::normal_mode::host::state() = 0x110;
                crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape_no_check_conceal();
            }
            let mapped = lang
                && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::normal_mode::host::current_buf(),
                )
                .read(reovim_state::typed_refs::FieldOffset::<
                    reovim_state::typed_refs::BufferTag,
                    i64,
                >::new(
                    crate::input::digraph::retired::B_P_IMINSERT
                )) == 1;
            if mapped {
                *crate::input::buffer::buffer_hf::no_mapping() -= 1;
                *crate::input::buffer::buffer_hf::allow_keys() -= 1;
                *crate::value::normal_mode::host::state() = if replace { 0x120 } else { 0x20 };
            }
            *key = buffer::reovim_plain_vgetc();
            if mapped {
                *crate::input::buffer::buffer_hf::no_mapping() += 1;
                *crate::input::buffer::buffer_hf::allow_keys() += 1;
            }
            *crate::value::normal_mode::host::state() = 0x1001;
            s.need_flushbuf |= showcmd::add_to_showcmd(*key);
            if !literal {
                if *key == 11
                    && ((*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags
                        & 8
                        != 0
                        || g)
                    && !core::ffi::CStr::from_ptr(
                        (*crate::value::window::host::buffer_cpoptions()).cast(),
                    )
                    .to_bytes()
                    .contains(&b'D')
                {
                    s.c = crate::input::digraph::reovim_get_digraph(false);
                    if s.c > 0 {
                        *key = s.c;
                        showcmd::del_from_showcmd(3);
                        s.need_flushbuf |= showcmd::add_to_showcmd(*key);
                    }
                }
                *key = crate::input::reader::language(*key, !lang);
            }
            if g && s.ca.next == 28 && matches!(s.ca.extra, 7 | 14) {
                s.ca.character = 28;
                s.ca.next = s.ca.extra;
                refresh_index(s);
            } else if s.ca.character == i32::from(b'g') && matches!(s.ca.next, 110 | 78) {
                (*s.ca.operator).operation = crate::value::operators::reovim_get_op_type(*key, 0);
            } else if *key == 28 {
                let mut wait = if *crate::input::reader::rh_hf::terminal_timeout_length() >= 0 {
                    *crate::input::reader::rh_hf::terminal_timeout_length()
                } else {
                    *crate::input::reader::rh_hf::timeout_length()
                } as i32;
                loop {
                    s.c = buffer::reovim_vpeekc();
                    if s.c > 0 || wait <= 0 {
                        break;
                    }
                    crate::command::lifecycle::reovim_cmd_sleep(i64::from(wait.min(50)), false);
                    wait -= 50;
                }
                if s.c > 0 {
                    s.c = buffer::reovim_plain_vgetc();
                    if matches!(s.c, 7 | 14) {
                        s.ca.character = 28;
                        s.ca.next = s.c;
                        refresh_index(s);
                    } else {
                        buffer::reovim_vungetc(s.c);
                    }
                }
            }
            if lang {
                read_composing(s);
            }
        }
        *crate::input::buffer::buffer_hf::no_mapping() -= 1;
        *crate::input::buffer::buffer_hf::allow_keys() -= 1;
    }
}

fn reset_register() {
    // SAFETY: Single-threaded editor runtime; register globals are live.
    unsafe {
        let reg = crate::input::register::reovim_get_default_register_name();
        crate::value::normal_mode::retired::set_reg_var(reg);
    }
}

fn normal_finish_command(s: &mut NormalState) {
    // SAFETY: Single-threaded editor runtime; `s.ca.operator` points to `s.oa` and
    // global editor state (`curwin`, `finish_op`, `NV_CMDS`) is initialized.
    unsafe {
        let mut visual_op = false;
        if !s.command_finished {
            if !*crate::value::normal_mode::host::finish_op()
                && s.oa.operation == OP_NOP
                && (s.idx < 0
                    || (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags
                        & 0x100
                        == 0)
            {
                clearop(&mut s.oa);
                reset_register();
            }
            if s.old_mapped_len > 0 {
                s.old_mapped_len = buffer::reovim_typebuf_maplen();
            }
            if s.ca.character != *crate::value::normal_mode::host::keys().add(K_IGNORE)
                && s.ca.character != *crate::value::normal_mode::host::showcmd_ignored().add(4)
            {
                visual_op = *crate::value::normal_mode::host::visual_active()
                    && !matches!(s.oa.operation, OP_NOP | 10);
                crate::value::operators::reovim_do_pending_operator(
                    (&raw mut s.ca).cast(),
                    s.old_col,
                    false,
                );
            }
            if normal_need_redraw_mode_message(s) {
                normal_redraw_mode_message();
            }
        }
        *crate::message::host::nowait() = false;
        if *crate::value::normal_mode::host::finish_op() || visual_op {
            reset_register();
        }
        let finished = *crate::value::normal_mode::host::finish_op();
        if s.oa.operation == OP_NOP {
            *crate::value::normal_mode::host::finish_op() = false;
            crate::value::normal_mode::retired::may_trigger_modechanged();
        }
        if finished
            || s.ca.character == i32::from(b'r')
            || (s.ca.character == i32::from(b'g') && s.ca.next == i32::from(b'r'))
        {
            crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        }
        if s.oa.operation == OP_NOP
            && s.oa.register == 0
            && s.ca.character != crate::input::state::EVENT_KEY
        {
            showcmd::clear_showcmd();
        }
        crate::value::marks::reovim_checkpcmark();
        crate::allocation::reovim_xfree(s.ca.search.cast());
        crate::value::mbyte::reovim_mb_check_adjust_col(
            *crate::value::normal_mode::host::current_win(),
        );
        if s.toplevel
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_win(),
            )
            .read(reovim_state::typed_refs::win::SCROLLBIND)
                != 0
        {
            crate::cursor::viewport::reovim_validate_cursor(
                *crate::value::normal_mode::host::current_win(),
            );
            scrollbind::do_check_scrollbind(true);
        }
        if s.toplevel
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_win(),
            )
            .read(reovim_state::typed_refs::win::CURSORBIND)
                != 0
        {
            crate::cursor::viewport::reovim_validate_cursor(
                *crate::value::normal_mode::host::current_win(),
            );
            crate::cursor::viewport::scroll::reovim_do_check_cursorbind();
        }
        let resume_edit = || {
            reovim_base::editor_globals::restart_edit() != 0
                && !*crate::value::normal_mode::host::visual_active()
                && s.old_mapped_len == 0
        };
        if s.oa.operation == OP_NOP
            && (resume_edit() || reovim_base::editor_globals::restart_visual_select() == 1)
            && s.ca.result & CA_COMMAND_BUSY == 0
            && crate::value::normal_mode::retired::callbacks::stuff_is_empty()
            && s.oa.register == 0
        {
            if reovim_base::editor_globals::restart_visual_select() == 1 {
                *crate::value::normal_mode::host::visual_select() = true;
                reovim_base::editor_globals::set_visual_select_reg(0);
                crate::value::normal_mode::retired::may_trigger_modechanged();
                crate::value::normal_mode::retired::callbacks::show_mode();
                reovim_base::editor_globals::set_restart_visual_select(0);
            }
            if resume_edit() {
                crate::value::normal_mode::retired::edit(
                    reovim_base::editor_globals::restart_edit(),
                    false,
                    1,
                );
            }
        }
        if reovim_base::editor_globals::restart_visual_select() == 2 {
            reovim_base::editor_globals::set_restart_visual_select(1);
        }
        reovim_base::editor_globals::set_opcount(s.ca.operator_count);
    }
}

fn dispatch_command(s: &mut NormalState) -> bool {
    // SAFETY: Single-threaded editor runtime; `s.idx` indexes `NV_CMDS` once checked >= 0,
    // and `s.ca.operator` points to `s.oa`.
    unsafe {
        if s.idx < 0 {
            clearopbeep(&mut s.oa);
            return false;
        }
        if (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags & 0x200 != 0
            && check_text_or_curbuf_locked(Some(&mut s.oa))
        {
            return false;
        }
        if *crate::value::normal_mode::host::visual_active()
            && normal_handle_special_visual_command(s)
        {
            return false;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::normal_mode::host::current_win(),
        )
        .read(reovim_state::typed_refs::win::RIGHTLEFT)
            != 0
            && *crate::input::buffer::buffer_hf::key_typed()
            && !reovim_base::editor_globals::key_stuffed()
            && (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags & 0x80 != 0
        {
            normal_invert_horizontal(s);
        }
        if normal_need_additional_char(s) {
            normal_get_additional_char(s);
        }
        if s.need_flushbuf {
            crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        }
        if s.ca.character != *crate::value::normal_mode::host::keys().add(K_IGNORE)
            && s.ca.character != crate::input::state::EVENT_KEY
        {
            *crate::value::normal_mode::host::did_cursorhold() = false;
        }
        *crate::value::normal_mode::host::state() = 1;
        if s.ca.next == 27 || s.ca.extra == 27 {
            clearop(&mut s.oa);
            return false;
        }
        if s.ca.character != *crate::value::normal_mode::host::keys().add(K_IGNORE) {
            reovim_base::editor_globals::set_msg_didout(false);
            reovim_base::editor_globals::set_msg_col(0);
        }
        s.old_pos = *cursor();
        if !*crate::value::normal_mode::host::visual_active()
            && *crate::value::normal_mode::host::start_selection_keys()
        {
            let flags = (*crate::value::normal_mode::host::commands().add(s.idx as usize)).flags;
            if flags & NV_SS != 0 {
                start_selection();
                unshift_special(&mut s.ca);
                refresh_index(s);
            } else if flags & NV_SSS != 0
                && reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT != 0
            {
                start_selection();
                reovim_base::editor_globals::set_mod_mask(
                    reovim_base::editor_globals::mod_mask() & !MOD_MASK_SHIFT,
                );
            }
        }
        let command = &*crate::value::normal_mode::host::commands().add(s.idx as usize);
        s.ca.argument = i32::from(command.argument);
        (command.handler)(&mut s.ca);
        true
    }
}

/// # Safety
/// `state` is the `VimState` header of a live `NormalState`.
pub unsafe fn reovim_normal_execute(state: *mut VimState, key: i32) -> i32 {
    // SAFETY: `state` is the `VimState` header of a live `NormalState`.
    unsafe {
        let s = &mut *state.cast::<NormalState>();
        s.command_finished = false;
        s.ctrl_w = false;
        s.old_col = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::normal_mode::host::current_win(),
        )
        .read(reovim_state::typed_refs::win::CURSWANT);
        s.c = crate::input::reader::language(
            key,
            crate::input::state::reovim_get_real_state() != 0x40,
        );
        if reovim_base::editor_globals::restart_edit() == 0 {
            s.old_mapped_len = 0;
        } else if s.old_mapped_len != 0
            || (*crate::value::normal_mode::host::visual_active()
                && s.mapped_len == 0
                && buffer::reovim_typebuf_maplen() > 0)
        {
            s.old_mapped_len = buffer::reovim_typebuf_maplen();
        }
        if s.c == 0 {
            s.c = crate::value::normal_mode::ZERO_KEY as i32;
        }
        if *crate::value::normal_mode::host::visual_active()
            && *crate::value::normal_mode::host::visual_select()
            && (crate::options::retired::vim_isprintc(s.c)
                || matches!(s.c, 10 | 13)
                || s.c == crate::value::normal_mode::KEYPAD_ENTER as i32)
        {
            let len = buffer::reovim_ins_char_typebuf(
                reovim_base::editor_globals::vgetc_char(),
                reovim_base::editor_globals::vgetc_mod_mask(),
                true,
            );
            if *crate::input::buffer::buffer_hf::key_typed() {
                buffer::reovim_ungetchars(len);
            }
            s.c = i32::from(if reovim_base::editor_globals::restart_edit() != 0 {
                b'd'
            } else {
                b'c'
            });
            *crate::message::host::nowait() = true;
            s.old_mapped_len = 0;
        }
        s.need_flushbuf = showcmd::add_to_showcmd(s.c);
        while normal_get_command_count(s) {}
        if s.c == crate::input::state::EVENT_KEY {
            s.oa.previous_operator_count = s.ca.operator_count;
            s.oa.previous_count = s.ca.count;
        } else {
            s.ca.count = combine_operator_count(s.ca.count, s.ca.operator_count);
        }
        s.ca.operator_count = s.ca.count;
        s.ca.count_one = if s.ca.count == 0 { 1 } else { s.ca.count };
        if s.toplevel && buffer::reovim_readbuf1_empty() {
            crate::value::normal_mode::retired::set_vcount(
                i64::from(s.ca.count),
                i64::from(s.ca.count_one),
                s.set_prevcount,
            );
        }
        if s.ctrl_w {
            s.ca.next = s.c;
            s.ca.character = 23;
        } else {
            s.ca.character = s.c;
        }
        refresh_index(s);
        if !dispatch_command(s) {
            s.command_finished = true;
        }
        normal_finish_command(s);
        1
    }
}
pub(super) use reovim_normal_execute as normal_execute;
