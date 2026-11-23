//! Normal-state entry, command preparation and checks before waiting for input.
use super::*;
use crate::cursor::mouse::control::Command;
use crate::input::{buffer, buffer::OperatorArguments, state::VimState};
use core::mem::{MaybeUninit, offset_of, size_of};

#[repr(C)]
pub struct NormalState {
    state: VimState,
    command_finished: bool,
    ctrl_w: bool,
    need_flushbuf: bool,
    set_prevcount: bool,
    previous_got_int: bool,
    cmdwin: bool,
    noexmode: bool,
    toplevel: bool,
    oa: OperatorArguments,
    ca: Command,
    mapped_len: i32,
    old_mapped_len: i32,
    idx: i32,
    c: i32,
    old_col: i32,
    old_pos: Position,
}

const _: () = {
    assert!(size_of::<NormalState>() == 232);
    assert!(offset_of!(NormalState, oa) == 24 && offset_of!(NormalState, ca) == 112);
    assert!(offset_of!(NormalState, mapped_len) == 200 && offset_of!(NormalState, old_pos) == 220);
};

unsafe fn normal_state_init(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        ptr::write_bytes(s, 0, 1);
        (&raw mut (*s).state).write(VimState {
            check: Some(h.normal_check),
            execute: h.normal_execute,
        });
    }
}
export!(reovim_normal_state_init,normal_state_init,(s:*mut NormalState) -> ());

unsafe fn normal_enter(h: &NormalHost, cmdwin: bool, noexmode: bool) {
    unsafe {
        let mut storage = MaybeUninit::uninit();
        let s = storage.as_mut_ptr();
        normal_state_init(h, s);
        let previous = h.current_oap.replace((&raw mut (*s).oa).cast());
        (*s).cmdwin = cmdwin;
        (*s).noexmode = noexmode;
        (*s).toplevel = (!cmdwin || *h.cmdwin_result == 0) && !noexmode;
        crate::input::state::reovim_state_enter(&raw mut (*s).state, h.input_state);
        *h.current_oap = previous;
    }
}
export!(reovim_normal_enter,normal_enter,(cmdwin:bool,noexmode:bool) -> ());

unsafe fn normal_prepare(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        let ca = &raw mut (*s).ca;
        ptr::write_bytes(ca, 0, 1);
        (*ca).operator = &raw mut (*s).oa;
        (*ca).operator_count = *h.opcount;
        let finishing = (*s).oa.operation != OP_NOP;
        if h.finish_op.replace(finishing) != finishing {
            crate::ui::reovim_ui_cursor_shape((*h.messages).ui);
        }
        (h.may_trigger_modechanged)();
        (*s).set_prevcount = !*h.finish_op && (*s).oa.register == 0;
        if (*s).set_prevcount {
            (*ca).operator_count = 0;
        }
        if (*s).oa.previous_operator_count > 0 || (*s).oa.previous_count > 0 {
            (*ca).operator_count = (*s).oa.previous_operator_count;
            (*ca).count = (*s).oa.previous_count;
            (*s).oa.previous_operator_count = 0;
            (*s).oa.previous_count = 0;
        }
        let input = (*h.input_state).buffers;
        (*s).mapped_len = buffer::reovim_typebuf_maplen(input);
        *h.state = 0x1001; // MODE_NORMAL_BUSY
        if (*s).toplevel && buffer::reovim_readbuf1_empty(input) {
            set_vcount_ca(h, ca.cast(), &raw mut (*s).set_prevcount);
        }
    }
}
export!(reovim_normal_prepare,normal_prepare,(s:*mut NormalState) -> ());

unsafe fn normal_cmd(h: &NormalHost, oap: *mut OperatorArguments, toplevel: bool) {
    unsafe {
        let mut storage = MaybeUninit::uninit();
        let s = storage.as_mut_ptr();
        normal_state_init(h, s);
        (*s).toplevel = toplevel;
        let oa = &raw mut (*s).oa;
        ptr::copy_nonoverlapping(oap, oa, 1);
        normal_prepare(h, s);
        let key = buffer::reovim_safe_vgetc((*h.input_state).buffers);
        (h.normal_execute)(&raw mut (*s).state, key);
        ptr::copy_nonoverlapping(oa, oap, 1);
    }
}
export!(reovim_normal_cmd,normal_cmd,(oap:*mut OperatorArguments,toplevel:bool) -> ());

unsafe fn check_text_locked(h: &NormalHost, oa: *mut c_void) -> bool {
    unsafe {
        if !crate::completion::reovim_text_locked((*h.command_line).base) {
            return false;
        }
        if !oa.is_null() {
            clearopbeep(h, oa);
        }
        crate::completion::boundary::reovim_text_locked_msg(h.command_line);
        true
    }
}
export!(reovim_check_text_locked,check_text_locked,(oa:*mut c_void) -> bool);

pub(super) unsafe fn check_text_or_curbuf_locked(h: &NormalHost, oa: *mut c_void) -> bool {
    unsafe {
        if check_text_locked(h, oa) {
            return true;
        }
        if !crate::completion::reovim_curbuf_locked((*h.command_line).base) {
            return false;
        }
        if !oa.is_null() {
            clearop(h, oa);
        }
        true
    }
}
export!(reovim_check_text_or_curbuf_locked,check_text_or_curbuf_locked,(oa:*mut c_void) -> bool);

const NV_NCH: u16 = 1;
const NV_NCH_NOP: u16 = 3;
const NV_NCH_ALW: u16 = 5;
const NV_SS: u16 = 16;
const NV_SSS: u16 = 32;
const NV_STS: u16 = 64;

unsafe fn normal_need_additional_char(h: &NormalHost, s: *mut NormalState) -> bool {
    unsafe {
        let flags = (*h.commands.add((*s).idx as usize)).flags;
        let pending = (*s).oa.operation != OP_NOP;
        let key = (*s).ca.character;
        flags & NV_NCH != 0
            && ((flags & NV_NCH_NOP == NV_NCH_NOP && !pending)
                || flags & NV_NCH_ALW == NV_NCH_ALW
                || (key == i32::from(b'q')
                    && !pending
                    && *h.reg_recording == 0
                    && *h.reg_executing == 0)
                || ((key == i32::from(b'a') || key == i32::from(b'i'))
                    && (pending || *h.visual_active)))
    }
}
export!(reovim_normal_need_additional_char,normal_need_additional_char,(s:*mut NormalState) -> bool);

unsafe fn refresh_index(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        (*s).idx = command_index::reovim_find_command(
            (*s).ca.character,
            h.commands,
            h.command_index,
            h.command_count,
            *h.max_linear,
        );
    }
}

unsafe fn normal_handle_special_visual_command(h: &NormalHost, s: *mut NormalState) -> bool {
    unsafe {
        if *h.stop_selection_keys
            && (*h.commands.add((*s).idx as usize)).flags & NV_STS != 0
            && *h.mod_mask & MOD_MASK_SHIFT == 0
        {
            end_visual_mode(h);
            (h.redraw_inverted)();
        }
        if *h.start_selection_keys {
            let flags = (*h.commands.add((*s).idx as usize)).flags;
            if flags & NV_SS != 0 {
                unshift_special(h, (&raw mut (*s).ca).cast());
                refresh_index(h, s);
                if (*s).idx < 0 {
                    clearopbeep(h, (&raw mut (*s).oa).cast());
                    return true;
                }
            } else if flags & NV_SSS != 0 {
                *h.mod_mask &= !MOD_MASK_SHIFT;
            }
        }
        false
    }
}
export!(reovim_normal_handle_special_visual_command,normal_handle_special_visual_command,(s:*mut NormalState) -> bool);

unsafe fn normal_invert_horizontal(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        for (right, left) in [
            (i32::from(b'l'), i32::from(b'h')),
            (i32::from(b'>'), i32::from(b'<')),
            (*h.keys.add(1), *h.keys.add(3)),
            (*h.keys, *h.keys.add(2)),
            (*h.keys.add(19), *h.keys.add(20)),
        ] {
            if (*s).ca.character == right {
                (*s).ca.character = left;
                break;
            }
            if (*s).ca.character == left {
                (*s).ca.character = right;
                break;
            }
        }
        refresh_index(h, s);
    }
}
export!(reovim_normal_invert_horizontal,normal_invert_horizontal,(s:*mut NormalState) -> ());

unsafe fn normal_check_stuff_buffer(h: &NormalHost, _s: *mut NormalState) {
    unsafe {
        if buffer::reovim_stuff_empty((*h.input_state).buffers) {
            *h.did_timestamps = false;
            if *(*h.messages).need_timestamps {
                ((*h.messages).check_timestamps)(0);
            }
            if *(*h.input_state).wait_return {
                crate::message::reovim_wait_return(0, h.messages);
            }
        }
    }
}
export!(reovim_normal_check_stuff_buffer,normal_check_stuff_buffer,(s:*mut NormalState) -> ());

unsafe fn normal_check_interrupt(h: &NormalHost, s: *mut NormalState) {
    unsafe {
        if *h.got_int {
            if (*s).noexmode
                && *(*h.messages).global_busy != 0
                && !*h.exmode
                && (*s).previous_got_int
            {
                *h.exmode = true;
                *h.state = 1; // MODE_NORMAL
            } else if *(*h.messages).global_busy == 0 || !*h.exmode {
                if !*(*h.messages).quit_more {
                    buffer::reovim_vgetc((*h.input_state).buffers);
                }
                *h.got_int = false;
            }
            (*s).previous_got_int = true;
        } else {
            (*s).previous_got_int = false;
        }
    }
}
export!(reovim_normal_check_interrupt,normal_check_interrupt,(s:*mut NormalState) -> ());

unsafe fn normal_check_safe_state(h: &NormalHost, _s: *mut NormalState) {
    unsafe {
        crate::input::state::reovim_may_trigger_safestate(
            !op_pending(h) && *h.restart_edit == 0,
            h.input_state,
        );
    }
}
export!(reovim_normal_check_safe_state,normal_check_safe_state,(s:*mut NormalState) -> ());

unsafe fn normal_check_folds(h: &NormalHost, _s: *mut NormalState) {
    unsafe {
        crate::fold::finish::reovim_fold_visual(h.folds);
        let query = &*(*h.folds).query;
        let control = &*query.control;
        if crate::fold::reovim_fold_any(*h.current_win, control.tree) != 0
            && !buffer::reovim_char_avail((*h.input_state).buffers)
        {
            crate::fold::reovim_fold_check_close(control);
            if *h.foldopen_flags & h.foldopen_all as u32 != 0 {
                crate::fold::reovim_fold_open_cursor(query);
            }
        }
    }
}
export!(reovim_normal_check_folds,normal_check_folds,(s:*mut NormalState) -> ());

unsafe fn count_key(h: &NormalHost, s: *mut NormalState, between_digits: bool) {
    unsafe {
        let b = &*(*h.input_state).buffers;
        if (*s).ctrl_w {
            *b.no_mapping += 1;
            *b.allow_keys += 1;
        }
        if between_digits {
            *h.no_zero_mapping += 1;
        }
        let c = buffer::reovim_plain_vgetc(b);
        (*s).c = crate::input::reader::language(c, true, &*(*b.reader).mapping);
        if between_digits {
            *h.no_zero_mapping -= 1;
        }
        if (*s).ctrl_w {
            *b.no_mapping -= 1;
            *b.allow_keys -= 1;
        }
        (*s).need_flushbuf |= showcmd::add_to_showcmd(h, (*s).c);
    }
}

unsafe fn normal_get_command_count(h: &NormalHost, s: *mut NormalState) -> bool {
    unsafe {
        if *h.visual_active && *h.visual_select {
            return false;
        }
        loop {
            let c = (*s).c;
            let delete = c == *h.keys.add(K_DEL) || c == *h.keys.add(K_KDEL);
            if (i32::from(b'1')..=i32::from(b'9')).contains(&c)
                || ((*s).ca.count != 0 && c == i32::from(b'0'))
            {
                (*s).ca.count = if (*s).ca.count > 99_999_999 {
                    999_999_999
                } else {
                    (*s).ca.count * 10 + c - i32::from(b'0')
                };
            } else if (*s).ca.count != 0 && delete {
                (*s).ca.count /= 10;
                showcmd::del_from_showcmd(h, 4);
            } else {
                break;
            }
            if (*s).toplevel && buffer::reovim_readbuf1_empty((*h.input_state).buffers) {
                set_vcount_ca(h, (&raw mut (*s).ca).cast(), &raw mut (*s).set_prevcount);
            }
            count_key(h, s, true);
        }
        if (*s).c == 23 && !(*s).ctrl_w && (*s).oa.operation == OP_NOP {
            (*s).ctrl_w = true;
            (*s).ca.operator_count = (*s).ca.count;
            (*s).ca.count = 0;
            count_key(h, s, false);
            return true;
        }
        false
    }
}
export!(reovim_normal_get_command_count,normal_get_command_count,(s:*mut NormalState) -> bool);
