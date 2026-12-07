//! Normal-state entry, command preparation and checks before waiting for input.
pub(super) mod commands;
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

unsafe fn normal_state_init(s: *mut NormalState) {
    unsafe {
        ptr::write_bytes(s, 0, 1);
        (&raw mut (*s).state).write(VimState {
            check: Some(crate::value::normal_mode::retired::normal_check),
            execute: crate::value::normal_mode::retired::normal_execute,
        });
    }
}
export!(reovim_normal_state_init,normal_state_init,(s:*mut NormalState) -> ());

unsafe fn normal_enter(cmdwin: bool, noexmode: bool) {
    unsafe {
        let mut storage = MaybeUninit::uninit();
        let s = storage.as_mut_ptr();
        normal_state_init(s);
        let previous =
            crate::value::normal_mode::host::current_oap().replace((&raw mut (*s).oa).cast());
        (*s).cmdwin = cmdwin;
        (*s).noexmode = noexmode;
        (*s).toplevel = (!cmdwin || reovim_base::editor_globals::cmdwin_result() == 0) && !noexmode;
        crate::input::state::reovim_state_enter(&raw mut (*s).state);
        *crate::value::normal_mode::host::current_oap() = previous;
    }
}
export!(reovim_normal_enter,normal_enter,(cmdwin:bool,noexmode:bool) -> ());

unsafe fn normal_prepare(s: *mut NormalState) {
    unsafe {
        let ca = &raw mut (*s).ca;
        ptr::write_bytes(ca, 0, 1);
        (*ca).operator = &raw mut (*s).oa;
        (*ca).operator_count = reovim_base::editor_globals::opcount();
        let finishing = (*s).oa.operation != OP_NOP;
        if crate::value::normal_mode::host::finish_op().replace(finishing) != finishing {
            crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        }
        crate::value::normal_mode::retired::may_trigger_modechanged();
        (*s).set_prevcount =
            !*crate::value::normal_mode::host::finish_op() && (*s).oa.register == 0;
        if (*s).set_prevcount {
            (*ca).operator_count = 0;
        }
        if (*s).oa.previous_operator_count > 0 || (*s).oa.previous_count > 0 {
            (*ca).operator_count = (*s).oa.previous_operator_count;
            (*ca).count = (*s).oa.previous_count;
            (*s).oa.previous_operator_count = 0;
            (*s).oa.previous_count = 0;
        }
        (*s).mapped_len = buffer::reovim_typebuf_maplen();
        *crate::value::normal_mode::host::state() = 0x1001; // MODE_NORMAL_BUSY
        if (*s).toplevel && buffer::reovim_readbuf1_empty() {
            set_vcount_ca(ca.cast(), &raw mut (*s).set_prevcount);
        }
    }
}
export!(reovim_normal_prepare,normal_prepare,(s:*mut NormalState) -> ());

unsafe fn normal_cmd(oap: *mut OperatorArguments, toplevel: bool) {
    unsafe {
        let mut storage = MaybeUninit::uninit();
        let s = storage.as_mut_ptr();
        normal_state_init(s);
        (*s).toplevel = toplevel;
        let oa = &raw mut (*s).oa;
        ptr::copy_nonoverlapping(oap, oa, 1);
        normal_prepare(s);
        let key = buffer::reovim_safe_vgetc();
        commands::normal_execute(&raw mut (*s).state, key);
        ptr::copy_nonoverlapping(oa, oap, 1);
    }
}
export!(reovim_normal_cmd,normal_cmd,(oap:*mut OperatorArguments,toplevel:bool) -> ());

pub(super) unsafe fn check_text_locked(oa: *mut c_void) -> bool {
    unsafe {
        if !crate::completion::reovim_text_locked() {
            return false;
        }
        if !oa.is_null() {
            clearopbeep(oa);
        }
        crate::completion::boundary::reovim_text_locked_msg();
        true
    }
}
export!(reovim_check_text_locked,check_text_locked,(oa:*mut c_void) -> bool);

pub(super) unsafe fn check_text_or_curbuf_locked(oa: *mut c_void) -> bool {
    unsafe {
        if check_text_locked(oa) {
            return true;
        }
        if !crate::completion::reovim_curbuf_locked() {
            return false;
        }
        if !oa.is_null() {
            clearop(oa);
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

unsafe fn normal_need_additional_char(s: *mut NormalState) -> bool {
    unsafe {
        let flags = (*crate::value::normal_mode::host::commands().add((*s).idx as usize)).flags;
        let pending = (*s).oa.operation != OP_NOP;
        let key = (*s).ca.character;
        flags & NV_NCH != 0
            && ((flags & NV_NCH_NOP == NV_NCH_NOP && !pending)
                || flags & NV_NCH_ALW == NV_NCH_ALW
                || (key == i32::from(b'q')
                    && !pending
                    && reovim_base::editor_globals::reg_recording() == 0
                    && reovim_base::editor_globals::reg_executing() == 0)
                || ((key == i32::from(b'a') || key == i32::from(b'i'))
                    && (pending || *crate::value::normal_mode::host::visual_active())))
    }
}
export!(reovim_normal_need_additional_char,normal_need_additional_char,(s:*mut NormalState) -> bool);

unsafe fn refresh_index(s: *mut NormalState) {
    unsafe {
        (*s).idx = command_index::find_command(
            (*s).ca.character,
            core::slice::from_raw_parts(crate::value::normal_mode::host::commands(), 188_usize),
            core::slice::from_raw_parts(
                crate::value::normal_mode::host::command_index(),
                188_usize,
            ),
            *crate::value::normal_mode::host::max_linear(),
        );
    }
}

unsafe fn normal_handle_special_visual_command(s: *mut NormalState) -> bool {
    unsafe {
        if reovim_base::editor_globals::km_stopsel()
            && (*crate::value::normal_mode::host::commands().add((*s).idx as usize)).flags & NV_STS
                != 0
            && reovim_base::editor_globals::mod_mask() & MOD_MASK_SHIFT == 0
        {
            end_visual_mode();
            crate::value::normal_mode::retired::callbacks::redraw_inverted();
        }
        if *crate::value::normal_mode::host::start_selection_keys() {
            let flags = (*crate::value::normal_mode::host::commands().add((*s).idx as usize)).flags;
            if flags & NV_SS != 0 {
                unshift_special((&raw mut (*s).ca).cast());
                refresh_index(s);
                if (*s).idx < 0 {
                    clearopbeep((&raw mut (*s).oa).cast());
                    return true;
                }
            } else if flags & NV_SSS != 0 {
                reovim_base::editor_globals::set_mod_mask(
                    reovim_base::editor_globals::mod_mask() & !MOD_MASK_SHIFT,
                );
            }
        }
        false
    }
}
export!(reovim_normal_handle_special_visual_command,normal_handle_special_visual_command,(s:*mut NormalState) -> bool);

unsafe fn normal_invert_horizontal(s: *mut NormalState) {
    unsafe {
        for (right, left) in [
            (i32::from(b'l'), i32::from(b'h')),
            (i32::from(b'>'), i32::from(b'<')),
            (
                *crate::value::normal_mode::host::keys().add(1),
                *crate::value::normal_mode::host::keys().add(3),
            ),
            (
                *crate::value::normal_mode::host::keys(),
                *crate::value::normal_mode::host::keys().add(2),
            ),
            (
                *crate::value::normal_mode::host::keys().add(19),
                *crate::value::normal_mode::host::keys().add(20),
            ),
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
        refresh_index(s);
    }
}
export!(reovim_normal_invert_horizontal,normal_invert_horizontal,(s:*mut NormalState) -> ());

unsafe fn normal_check_stuff_buffer(_s: *mut NormalState) {
    unsafe {
        if buffer::reovim_stuff_empty() {
            *crate::value::normal_mode::host::did_timestamps() = false;
            if reovim_base::editor_globals::need_check_timestamps() {
                crate::fileio::retired::c_check_timestamps(0);
            }
            if *crate::input::state::state_hf::wait_return() {
                crate::message::reovim_wait_return(0);
            }
        }
    }
}
export!(reovim_normal_check_stuff_buffer,normal_check_stuff_buffer,(s:*mut NormalState) -> ());

unsafe fn normal_check_interrupt(s: *mut NormalState) {
    unsafe {
        if *crate::value::normal_mode::host::got_int() {
            if (*s).noexmode
                && reovim_base::editor_globals::global_busy() != 0
                && !reovim_base::editor_globals::exmode_active()
                && (*s).previous_got_int
            {
                reovim_base::editor_globals::set_exmode_active(true);
                *crate::value::normal_mode::host::state() = 1; // MODE_NORMAL
            } else if reovim_base::editor_globals::global_busy() == 0
                || !reovim_base::editor_globals::exmode_active()
            {
                if !*crate::message::host::quit_more() {
                    buffer::reovim_vgetc();
                }
                *crate::value::normal_mode::host::got_int() = false;
            }
            (*s).previous_got_int = true;
        } else {
            (*s).previous_got_int = false;
        }
    }
}
export!(reovim_normal_check_interrupt,normal_check_interrupt,(s:*mut NormalState) -> ());

unsafe fn normal_check_safe_state(_s: *mut NormalState) {
    unsafe {
        crate::input::state::reovim_may_trigger_safestate(
            !op_pending() && reovim_base::editor_globals::restart_edit() == 0,
        );
    }
}
export!(reovim_normal_check_safe_state,normal_check_safe_state,(s:*mut NormalState) -> ());

unsafe fn normal_check_folds(_s: *mut NormalState) {
    unsafe {
        crate::fold::finish::reovim_fold_visual();
        if crate::fold::reovim_fold_any(*crate::value::normal_mode::host::current_win()) != 0
            && !buffer::reovim_char_avail()
        {
            crate::fold::reovim_fold_check_close();
            if *crate::value::normal_mode::host::foldopen_flags() & 1_usize as u32 != 0 {
                crate::fold::reovim_fold_open_cursor();
            }
        }
    }
}
export!(reovim_normal_check_folds,normal_check_folds,(s:*mut NormalState) -> ());

unsafe fn count_key(s: *mut NormalState, between_digits: bool) {
    unsafe {
        if (*s).ctrl_w {
            *crate::input::buffer::buffer_hf::no_mapping() += 1;
            *crate::input::buffer::buffer_hf::allow_keys() += 1;
        }
        if between_digits {
            reovim_base::editor_globals::add_no_zero_mapping(1);
        }
        let c = buffer::reovim_plain_vgetc();
        (*s).c = crate::input::reader::language(c, true);
        if between_digits {
            reovim_base::editor_globals::add_no_zero_mapping(-1);
        }
        if (*s).ctrl_w {
            *crate::input::buffer::buffer_hf::no_mapping() -= 1;
            *crate::input::buffer::buffer_hf::allow_keys() -= 1;
        }
        (*s).need_flushbuf |= showcmd::add_to_showcmd((*s).c);
    }
}

unsafe fn normal_get_command_count(s: *mut NormalState) -> bool {
    unsafe {
        if *crate::value::normal_mode::host::visual_active()
            && *crate::value::normal_mode::host::visual_select()
        {
            return false;
        }
        loop {
            let c = (*s).c;
            let delete = c == *crate::value::normal_mode::host::keys().add(K_DEL)
                || c == *crate::value::normal_mode::host::keys().add(K_KDEL);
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
                showcmd::del_from_showcmd(4);
            } else {
                break;
            }
            if (*s).toplevel && buffer::reovim_readbuf1_empty() {
                set_vcount_ca((&raw mut (*s).ca).cast(), &raw mut (*s).set_prevcount);
            }
            count_key(s, true);
        }
        if (*s).c == 23 && !(*s).ctrl_w && (*s).oa.operation == OP_NOP {
            (*s).ctrl_w = true;
            (*s).ca.operator_count = (*s).ca.count;
            (*s).ca.count = 0;
            count_key(s, false);
            return true;
        }
        false
    }
}
export!(reovim_normal_get_command_count,normal_get_command_count,(s:*mut NormalState) -> bool);

unsafe fn normal_need_redraw_mode_message(s: *mut NormalState) -> bool {
    unsafe {
        let pos = cursor();
        let restart = reovim_base::editor_globals::restart_edit() != 0;
        let same_visual_pos = *crate::value::normal_mode::host::visual_active()
            && (*s).old_pos.line == (*pos).line
            && (*s).old_pos.col == (*pos).col;
        let mode_overwrites_message = *crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
            && reovim_base::editor_globals::msg_silent() == 0
            && (restart || same_visual_pos)
            && (reovim_base::editor_globals::clear_cmdline()
                || reovim_base::editor_globals::redraw_cmdline())
            && (reovim_base::editor_globals::msg_didout()
                || (reovim_base::editor_globals::msg_didany()
                    && reovim_base::editor_globals::msg_scroll() != 0))
            && !*crate::message::host::nowait()
            && crate::value::normal_mode::retired::callbacks::key_typed();
        (mode_overwrites_message
            || (restart
                && !*crate::value::normal_mode::host::visual_active()
                && reovim_base::editor_globals::msg_scroll() != 0
                && reovim_base::editor_globals::emsg_on_display()))
            && (*s).oa.register == 0
            && (*s).ca.result & CA_COMMAND_BUSY == 0
            && crate::value::normal_mode::retired::callbacks::stuff_is_empty()
            && crate::value::normal_mode::retired::callbacks::typed()
            && *crate::message::host::error_silent() == 0
            && !*crate::message::host::assert_fails()
            && !reovim_base::editor_globals::did_wait_return()
            && (*s).oa.operation == OP_NOP
    }
}
export!(reovim_normal_need_redraw_mode_message,normal_need_redraw_mode_message,(s:*mut NormalState)->bool);

unsafe fn display_kept_message() {
    unsafe {
        // Display can clear keep_msg. Hold an independent NUL-terminated copy through the call.
        let text = core::ffi::CStr::from_ptr((*crate::message::host::kept()).cast())
            .to_bytes_with_nul()
            .to_vec();
        crate::message::reovim_msg(text.as_ptr(), reovim_base::editor_globals::keep_msg_hl_id());
    }
}

unsafe fn normal_redraw_mode_message(_s: *mut NormalState) {
    unsafe {
        let saved = *crate::value::normal_mode::host::state();
        if reovim_base::editor_globals::restart_edit() != 0 {
            *crate::value::normal_mode::host::state() = 0x10;
        }
        if reovim_base::editor_globals::must_redraw() != 0
            && !(*crate::message::host::kept()).is_null()
            && !reovim_base::editor_globals::emsg_on_display()
        {
            let kept = crate::message::host::kept().replace(ptr::null_mut());
            crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
            *crate::message::host::kept() = kept;
            display_kept_message();
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
        crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        if reovim_base::editor_globals::msg_scroll() != 0
            || reovim_base::editor_globals::emsg_on_display()
        {
            crate::message::reovim_msg_delay(1003, true);
        }
        crate::message::reovim_msg_delay(3003, false);
        *crate::value::normal_mode::host::state() = saved;
        reovim_base::editor_globals::set_msg_scroll(0);
        reovim_base::editor_globals::set_emsg_on_display(false);
    }
}
export!(reovim_normal_redraw_mode_message,normal_redraw_mode_message,(s:*mut NormalState)->());

unsafe fn update_normal_cursor() {
    unsafe {
        crate::cursor::viewport::scroll::reovim_update_topline(
            *crate::value::normal_mode::host::current_win(),
        );
        crate::cursor::viewport::reovim_validate_cursor(
            *crate::value::normal_mode::host::current_win(),
        );
    }
}

unsafe fn normal_redraw(_s: *mut NormalState) {
    unsafe {
        update_normal_cursor();
        crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later(false);
        if reovim_base::editor_globals::must_redraw() != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        } else {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
            if reovim_base::editor_globals::redraw_cmdline()
                || reovim_base::editor_globals::clear_cmdline()
                || reovim_base::editor_globals::redraw_mode()
            {
                crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
            }
        }
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::value::normal_mode::host::current_buf(),
        )
        .field(reovim_state::typed_refs::buf::LAST_USED) =
            crate::value::window::eval_retired::reovim_buffer_current_time();
        if !(*crate::message::host::kept()).is_null() {
            reovim_base::editor_globals::set_msg_hist_off(true);
            display_kept_message();
            reovim_base::editor_globals::set_msg_hist_off(false);
        }
        if reovim_base::editor_globals::need_fileinfo()
            && !crate::options::reovim_shortmess(i32::from(b'F'))
        {
            crate::value::window::reovim_fileinfo(0, 1, false);
            reovim_base::editor_globals::set_need_fileinfo(false);
        }
        reovim_base::editor_globals::set_emsg_on_display(false);
        *crate::message::host::did_error() = 0;
        reovim_base::editor_globals::set_msg_didany(false);
        crate::message::reovim_may_clear_sb_text();
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    }
}
export!(reovim_normal_redraw,normal_redraw,(s:*mut NormalState)->());

unsafe fn normal_check(state: *mut VimState) -> i32 {
    unsafe {
        let s = state.cast::<NormalState>();
        normal_check_stuff_buffer(s);
        normal_check_interrupt(s);
        if *crate::ex_eval::retired::exc::thrown()
            && reovim_base::editor_globals::ex_normal_busy() == 0
        {
            crate::ex_eval::lifecycle::reovim_discard_current_exception();
        }
        if !reovim_base::editor_globals::exmode_active() {
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        *crate::message::host::quit_more() = false;
        crate::input::state::reovim_state_no_longer_safe(ptr::null());
        if reovim_base::editor_globals::skip_redraw()
            || reovim_base::editor_globals::exmode_active()
        {
            reovim_base::editor_globals::set_skip_redraw(false);
            crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
        } else if reovim_base::editor_globals::do_redraw()
            || crate::value::normal_mode::retired::callbacks::stuff_is_empty()
        {
            crate::value::normal_mode::retired::terminal_check_refresh();
            update_normal_cursor();
            crate::value::normal_events::reovim_normal_check_change_events(
                crate::value::normal_mode::host::change_events(),
            );
            normal_check_safe_state(s);
            if load::<i32>(*crate::value::window::host::current_tab(), 164_usize) != 0
                || reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
                    *crate::value::window::host::current_tab(),
                )
                .read(reovim_state::typed_refs::tab::DIFF_INVALID)
                    != 0
            {
                crate::value::normal_mode::retired::callbacks::update_diffs();
                *field::<i32>(*crate::value::window::host::current_tab(), 164_usize) = 0;
            }
            if reovim_base::editor_globals::diff_need_scrollbind() {
                scrollbind::check_scrollbind(0, 0);
                reovim_base::editor_globals::set_diff_need_scrollbind(false);
            }
            normal_check_folds(s);
            normal_redraw(s);
            reovim_base::editor_globals::set_do_redraw(false);
            crate::value::normal_mode::retired::callbacks::finish_startup_timing();
            crate::value::window::reovim_may_make_initial_scroll_size_snapshot();
        }
        reovim_base::editor_globals::set_may_garbage_collect(!(*s).cmdwin && !(*s).noexmode);
        crate::cursor::viewport::reovim_update_curswant();
        if reovim_base::editor_globals::exmode_active() {
            if (*s).noexmode {
                return 0;
            }
            crate::value::normal_mode::retired::do_exmode();
            return -1;
        }
        if (*s).cmdwin && reovim_base::editor_globals::cmdwin_result() != 0 {
            return 0;
        }
        normal_prepare(s);
        1
    }
}
export!(reovim_normal_check,normal_check,(state:*mut VimState)->i32);
