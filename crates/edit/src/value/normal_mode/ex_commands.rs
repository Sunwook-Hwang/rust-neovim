//! Command-line entry from Normal mode and numeric z commands.
use super::*;
use crate::{cursor::mouse::control::Command, input::buffer};

pub(super) unsafe fn nv_colon(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let key = (*cap).character == 4294940419_usize as i32;
        let lua = (*cap).character == 4294940675_usize as i32;
        if *h.visual_active() && !key && !lua {
            nv_operator(h, cap.cast());
            return;
        }
        let oa = (*cap).operator;
        if (*oa).operation != OP_NOP {
            (*oa).motion = 0;
            (*oa).inclusive = false;
        } else if (*cap).count != 0 && !key && !lua {
            crate::value::normal_mode::retired::stuffcharReadbuff(i32::from(b'.'));
            if (*cap).count > 1 {
                crate::value::normal_mode::retired::stuffReadbuff(c",.+".as_ptr().cast());
                crate::value::normal_mode::retired::stuffnumReadbuff((*cap).count - 1);
            }
        }
        let m = &*h.messages();
        if crate::value::normal_mode::retired::callbacks::key_typed() {
            crate::message::reovim_msg_ext_set_trigger(c"typed_cmd".as_ptr().cast(), m);
            crate::completion::reovim_compute_cmdrow(m.options());
        }
        let ok = if lua {
            buffer::reovim_map_execute_lua(true, false, crate::input::state::state_hf::buffers())
        } else {
            crate::value::normal_mode::retired::callbacks::ex_input(key, (*oa).operation != OP_NOP)
        };
        crate::message::reovim_msg_ext_set_trigger(c"".as_ptr().cast(), m);
        if !ok {
            clearop(h, oa.cast());
        } else if (*oa).operation != OP_NOP
            && ((*oa).start.line > line_count(h)
                || (*oa).start.col
                    > crate::value::normal_mode::retired::callbacks::line_len((*oa).start.line)
                || *m.did_error() != 0)
        {
            clearopbeep(h, oa.cast());
        }
    }
}
export!(reovim_nv_colon,nv_colon,(cap:*mut Command)->());

unsafe fn nv_zet_upper(h: &NormalHost, cap: *mut Command) {
    unsafe {
        if checkclearopq(h, (*cap).operator.cast()) {
            return;
        }
        let command = match u8::try_from((*cap).next) {
            Ok(b'Z') => c"x",
            Ok(b'Q') => c"q!",
            Ok(b'R') => match (*cap).count {
                1..=8 => c"restart!",
                9 => c"restart! +qall!",
                _ => c"restart",
            },
            _ => {
                clearopbeep(h, (*cap).operator.cast());
                return;
            }
        };
        crate::value::normal_mode::retired::do_cmdline_cmd(command.as_ptr().cast());
    }
}
export!(reovim_nv_Zet,nv_zet_upper,(cap:*mut Command)->());

pub(super) unsafe fn nv_z_get_count(h: &NormalHost, cap: *mut Command, key: *mut i32) -> bool {
    unsafe {
        let oa = (*cap).operator;
        if checkclearop(h, oa.cast()) {
            return false;
        }
        let mut count = *key - i32::from(b'0');
        let b = &*crate::input::state::state_hf::buffers();
        loop {
            *crate::input::buffer::buffer_hf::no_mapping() += 1;
            *crate::input::buffer::buffer_hf::allow_keys() += 1;
            let c = crate::input::reader::language(
                buffer::reovim_plain_vgetc(b),
                true,
                &*crate::input::reader::rh_hf::mapping(),
            );
            *crate::input::buffer::buffer_hf::no_mapping() -= 1;
            *crate::input::buffer::buffer_hf::allow_keys() -= 1;
            showcmd::add_to_showcmd(h, c);
            if c == *h.keys().add(K_DEL) || c == *h.keys().add(K_KDEL) {
                count /= 10;
            } else if (48..=57).contains(&c) {
                if crate::text::reovim_number_append(&mut count, c - 48) == 0 {
                    clearopbeep(h, oa.cast());
                    break;
                }
            } else if c == 13 {
                let win = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                    .cast::<crate::value::window::WindowHost>();
                crate::value::window::reovim_win_setheight_win(count, *h.current_win(), win);
                break;
            } else if matches!(c, 104 | 108)
                || c == *h.keys().add(K_LEFT)
                || c == *h.keys().add(K_RIGHT)
            {
                if count != 0 {
                    (*cap).count_one = count.wrapping_mul((*cap).count_one);
                }
                *key = c;
                return true;
            } else {
                clearopbeep(h, oa.cast());
                break;
            }
        }
        (*oa).operation = OP_NOP;
        false
    }
}
export!(reovim_nv_z_get_count,nv_z_get_count,(cap:*mut Command,key:*mut i32)->bool);

pub(super) unsafe fn nv_gotofile(h: &NormalHost, cap: *mut Command) {
    unsafe {
        let oa = (*cap).operator;
        if state::check_text_or_curbuf_locked(h, oa.cast()) {
            return;
        }
        let m = &*h.messages();
        let windows = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<crate::value::window::WindowHost>();
        if !crate::value::window::reovim_check_can_set_curbuf_disabled(windows) {
            return;
        }
        let mut line = -1;
        let path = crate::value::normal_mode::retired::grab_file_name((*cap).count_one, &mut line);
        if path.is_null() {
            clearop(h, oa.cast());
            return;
        }
        if (*m.options()).buffer_is_changed()
            && load::<i32>(*h.current_buf(), 136_usize) <= 1
            && !crate::value::normal_mode::retired::buf_hide(*h.current_buf())
        {
            crate::value::window::eval_retired::reovim_buffer_autowrite(*h.current_buf());
        }
        crate::value::normal_mode::retired::setpcmark();
        let result = crate::command::file_edit::reovim_do_ecmd(
            0,
            path,
            ptr::null_mut(),
            ptr::null_mut(),
            -1,
            i32::from(crate::value::normal_mode::retired::buf_hide(
                *h.current_buf(),
            )),
            *h.current_win(),
        );
        if result == 1 && (*cap).next == i32::from(b'F') && line >= 0 {
            (*cursor(h)).line = line;
            crate::value::normal_mode::retired::callbacks::check_lnum();
            crate::value::normal_mode::retired::beginline(BL_SOL | BL_FIX);
        }
        crate::allocation::reovim_xfree(path.cast(), m.allocation());
    }
}
export!(reovim_nv_gotofile,nv_gotofile,(cap:*mut Command)->());
