//! Command-line entry from Normal mode and numeric z commands.
use super::*;
use crate::{cursor::mouse::control::Command, input::buffer};

pub fn reovim_nv_colon(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `cap.operator` is a live `OperatorArguments`
    // and cmdline/message/visual globals are initialized.
    unsafe {
        let key = cap.character == 4294940419_usize as i32;
        let lua = cap.character == 4294940675_usize as i32;
        if *crate::value::normal_mode::host::visual_active() && !key && !lua {
            nv_operator(cap);
            return;
        }
        let oa = cap.operator;
        if (*oa).operation != OP_NOP {
            (*oa).motion = 0;
            (*oa).inclusive = false;
        } else if cap.count != 0 && !key && !lua {
            crate::value::normal_mode::retired::stuffcharReadbuff(i32::from(b'.'));
            if cap.count > 1 {
                crate::value::normal_mode::retired::stuffReadbuff(c",.+".as_ptr().cast());
                crate::value::normal_mode::retired::stuffnumReadbuff(cap.count - 1);
            }
        }
        if crate::value::normal_mode::retired::callbacks::key_typed() {
            crate::message::reovim_msg_ext_set_trigger(c"typed_cmd".as_ptr().cast());
            crate::completion::reovim_compute_cmdrow();
        }
        let ok = if lua {
            buffer::reovim_map_execute_lua(true, false)
        } else {
            crate::value::normal_mode::retired::callbacks::ex_input(key, (*oa).operation != OP_NOP)
        };
        crate::message::reovim_msg_ext_set_trigger(c"".as_ptr().cast());
        if !ok {
            clearop(&mut *oa);
        } else if (*oa).operation != OP_NOP
            && ((*oa).start.line > line_count()
                || (*oa).start.col
                    > crate::value::normal_mode::retired::callbacks::line_len((*oa).start.line)
                || reovim_base::editor_globals::did_emsg() != 0)
        {
            clearopbeep(&mut *oa);
        }
    }
}
pub(super) use reovim_nv_colon as nv_colon;

pub fn reovim_nv_zet_upper(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `cap.operator` is a live `OperatorArguments`.
    unsafe {
        if checkclearopq(&mut *cap.operator) {
            return;
        }
        let command = match u8::try_from(cap.next) {
            Ok(b'Z') => c"x",
            Ok(b'Q') => c"q!",
            Ok(b'R') => match cap.count {
                1..=8 => c"restart!",
                9 => c"restart! +qall!",
                _ => c"restart",
            },
            _ => {
                clearopbeep(&mut *cap.operator);
                return;
            }
        };
        crate::value::normal_mode::retired::do_cmdline_cmd(command.as_ptr().cast());
    }
}

pub(super) fn nv_z_get_count(cap: &mut Command, key: &mut i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `cap.operator` is a valid `OperatorArguments`
    // and input/window globals are initialized.
    unsafe {
        let oa = cap.operator;
        if checkclearop(&mut *oa) {
            return false;
        }
        let mut count = *key - i32::from(b'0');
        loop {
            *crate::input::buffer::buffer_hf::no_mapping() += 1;
            *crate::input::buffer::buffer_hf::allow_keys() += 1;
            let c = crate::input::reader::language(buffer::reovim_plain_vgetc(), true);
            *crate::input::buffer::buffer_hf::no_mapping() -= 1;
            *crate::input::buffer::buffer_hf::allow_keys() -= 1;
            showcmd::add_to_showcmd(c);
            if c == *crate::value::normal_mode::host::keys().add(K_DEL)
                || c == *crate::value::normal_mode::host::keys().add(K_KDEL)
            {
                count /= 10;
            } else if (48..=57).contains(&c) {
                if crate::text::reovim_number_append(&mut count, c - 48) == 0 {
                    clearopbeep(&mut *oa);
                    break;
                }
            } else if c == 13 {
                crate::value::window::reovim_win_setheight_win(
                    count,
                    *crate::value::normal_mode::host::current_win(),
                );
                break;
            } else if matches!(c, 104 | 108)
                || c == *crate::value::normal_mode::host::keys().add(K_LEFT)
                || c == *crate::value::normal_mode::host::keys().add(K_RIGHT)
            {
                if count != 0 {
                    cap.count_one = count.wrapping_mul(cap.count_one);
                }
                *key = c;
                return true;
            } else {
                clearopbeep(&mut *oa);
                break;
            }
        }
        (*oa).operation = OP_NOP;
        false
    }
}

pub(super) fn nv_gotofile(cap: &mut Command) {
    // SAFETY: Single-threaded editor runtime; `cap.operator` is a valid `OperatorArguments`
    // and `curbuf`/`curwin` are initialized.
    unsafe {
        let oa = cap.operator;
        if state::check_text_or_curbuf_locked(Some(&mut *oa)) {
            return;
        }
        if !crate::value::window::reovim_check_can_set_curbuf_disabled() {
            return;
        }
        let mut line = -1;
        let path = crate::value::normal_mode::retired::grab_file_name(cap.count_one, &mut line);
        if path.is_null() {
            clearop(&mut *oa);
            return;
        }
        if crate::options::host::buffer_is_changed()
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::normal_mode::host::current_buf(),
            )
            .read(reovim_state::typed_refs::FieldOffset::<
                reovim_state::typed_refs::BufferTag,
                i32,
            >::new(136))
                <= 1
            && !crate::value::normal_mode::retired::buf_hide(
                *crate::value::normal_mode::host::current_buf(),
            )
        {
            crate::value::window::eval_retired::reovim_buffer_autowrite(
                *crate::value::normal_mode::host::current_buf(),
            );
        }
        crate::value::normal_mode::retired::setpcmark();
        let result = crate::command::file_edit::reovim_do_ecmd(
            0,
            path,
            ptr::null_mut(),
            ptr::null_mut(),
            -1,
            i32::from(crate::value::normal_mode::retired::buf_hide(
                *crate::value::normal_mode::host::current_buf(),
            )),
            *crate::value::normal_mode::host::current_win(),
        );
        if result == 1 && cap.next == i32::from(b'F') && line >= 0 {
            (*cursor()).line = line;
            crate::value::normal_mode::retired::callbacks::check_lnum();
            crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
        }
        crate::allocation::reovim_xfree(path.cast());
    }
}
