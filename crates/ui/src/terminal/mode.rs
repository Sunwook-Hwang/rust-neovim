//! Terminal-mode state transitions, window options and terminal input dispatch.
use super::*;
use crate::{
    allocation::xstrdup,
    autocmd::dispatch::direct::has_event,
    cursor::{shape::parse_shape_opt, viewport::validate_cursor},
    input::{
        buffer::{map_execute_lua, merge_modifiers, paste_repeat},
        state::{VimState, may_trigger_modechanged, state_enter, state_handle_k_event},
    },
    options::strings::free_string_option,
    screen::{
        redraw_later, redraw_statuslines, setcursor, show_cursor_info_later, showmode, unshowmode,
        update_screen,
    },
    storage::buffer::do_buffer,
    ui::{ui_busy_stop, ui_cursor_shape, ui_flush},
    value::window::{control::win_valid, frame::direct::may_trigger_win_scrolled_resized},
};
use core::ffi::CStr;

// The native state loop sees the VimState prefix. Terminal mode owns the enclosing state.
#[repr(C)]
struct Mode {
    state: VimState,
    term: Terminal,
    save_rd: i32,
    close: bool,
    got_bsl: bool,
    got_bsl_o: bool,
    visible: bool,
    win_handle: i32,
    cul: bool,
    culopt: *mut u8,
    flags: u8,
    cuc: i32,
    so: i64,
    siso: i64,
}
#[repr(C)]
pub(super) struct Layout {
    pub(super) win_handle: usize,
    pub(super) win_buf: usize,
    pub(super) onebuf: usize,
    pub(super) win_flags: usize,
    pub(super) cul: usize,
    pub(super) culopt: usize,
    pub(super) cuc: usize,
    pub(super) so: usize,
    pub(super) siso: usize,
    pub(super) buf_handle: usize,
    pub(super) info_count: usize,
    pub(super) info_items: usize,
    pub(super) info_win: usize,
    pub(super) info_valid: usize,
    pub(super) info_opt: usize,
    pub(super) tick: usize,
    pub(super) last_i: usize,
    pub(super) last: usize,
    pub(super) refcount: usize,
    pub(super) destroy: usize,
    pub(super) close: usize,
    pub(super) resume: usize,
    pub(super) want_cursor: usize,
    pub(super) number: u8,
    pub(super) valid: i32,
    pub(super) some_valid: i32,
    pub(super) shape: i32,
    pub(super) enter: i32,
    pub(super) leave: i32,
    pub(super) text: i32,
    pub(super) wipe: i32,
    pub(super) first: i32,
    pub(super) forward: i32,
    pub(super) paste: i32,
    pub(super) event: i32,
    pub(super) command: i32,
    pub(super) lua: i32,
    pub(super) ignore: i32,
    pub(super) nop: i32,
    pub(super) run_cmd: unsafe extern "C" fn(),
}

unsafe fn redraw_options(s: &Mode, win: Terminal) {
    unsafe {
        let h = retired::mode_host();
        let opts = win.byte_add(h.onebuf);
        let cur_cul = read::<i32>(opts, h.cul) != 0;
        if s.cuc != read::<i32>(opts, h.cuc) {
            redraw_later(win, h.some_valid)
        } else if s.cul != cur_cul || cur_cul && s.flags != read::<u8>(win, h.win_flags) {
            redraw_later(win, h.valid)
        }
    }
}
unsafe extern "C" fn reovim_terminal_set_terminal_winopts(s: &mut Mode) {
    unsafe {
        let h = retired::mode_host();
        let win = *crate::startup::globals_retired::curwin
            .get()
            .cast::<Terminal>();
        let opts = win.byte_add(h.onebuf);
        debug_assert_eq!(s.win_handle, 0);
        s.win_handle = read(win, h.win_handle);
        s.cul = read::<i32>(opts, h.cul) != 0;
        s.culopt = ptr::null_mut();
        s.flags = read(win, h.win_flags);
        s.cuc = read(opts, h.cuc);
        s.so = read(opts, h.so);
        s.siso = read(opts, h.siso);
        if s.cul && s.flags & h.number != 0 {
            let p = read::<*mut u8>(opts, h.culopt);
            if CStr::from_ptr(p.cast()) != c"number" {
                s.culopt = p;
                write(opts, h.culopt, xstrdup(c"number".as_ptr().cast()));
            }
            write(win, h.win_flags, h.number);
        } else {
            write(opts, h.cul, 0i32);
        }
        write(opts, h.cuc, 0i32);
        write(opts, h.so, 0i64);
        write(opts, h.siso, 0i64);
        redraw_options(s, win);
    }
}
unsafe extern "C" fn reovim_terminal_unset_terminal_winopts(s: &mut Mode) {
    unsafe {
        let h = retired::mode_host();
        let win = crate::maps::pmap_get_int(
            crate::startup::globals_retired::window_handles.get().cast(),
            s.win_handle,
        );
        let mut opts: Terminal = ptr::null_mut();
        if !win.is_null() {
            let b: Terminal = read(win, h.win_buf);
            let handle = reovim_terminal_buf(s.term);
            if read::<i32>(b, h.buf_handle) == handle {
                opts = win.byte_add(h.onebuf);
                if win_valid(win) {
                    redraw_options(s, win)
                }
                write(win, h.win_flags, s.flags);
            } else {
                let buf = crate::api::helpers::find_buffer(handle);
                if !buf.is_null() {
                    let items = read::<*mut Terminal>(buf, h.info_items);
                    for i in 0..read::<usize>(buf, h.info_count) {
                        let info = *items.add(i);
                        if read::<Terminal>(info, h.info_win) == win
                            && read::<bool>(info, h.info_valid)
                        {
                            opts = info.byte_add(h.info_opt);
                            break;
                        }
                    }
                }
            }
        }
        if !opts.is_null() {
            if !s.culopt.is_null() {
                free_string_option(read(opts, h.culopt));
                write(opts, h.culopt, s.culopt);
                s.culopt = ptr::null_mut();
            }
            write(opts, h.cul, i32::from(s.cul));
            write(opts, h.cuc, s.cuc);
            write(opts, h.so, s.so);
            write(opts, h.siso, s.siso);
        }
        free_string_option(s.culopt);
        s.win_handle = 0;
    }
}
unsafe fn retain(term: Terminal) {
    unsafe {
        let off = retired::mode_host().refcount;
        write(term, off, read::<usize>(term, off) + 1);
    }
}
unsafe fn release(term: Terminal) {
    unsafe {
        let off = retired::mode_host().refcount;
        write(term, off, read::<usize>(term, off) - 1);
    }
}
unsafe fn close_terminal(term: Terminal) {
    unsafe {
        let h = retired::mode_host();
        write(term, h.destroy, true);
        read::<unsafe extern "C" fn(Terminal)>(term, h.close)(read(
            term,
            retired::transport().data,
        ));
    }
}
unsafe fn autocmd(event: i32) {
    unsafe {
        crate::autocmd::apply_autocmds(event, ptr::null(), ptr::null(), false, *CURBUF);
    }
}
unsafe fn update_tick(off: usize) {
    unsafe {
        write(
            *CURBUF,
            off,
            read::<i64>(*CURBUF, retired::mode_host().tick),
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_terminal_enter() -> bool {
    unsafe {
        let h = retired::mode_host();
        let buf = *CURBUF;
        let term = current();
        let mut s = Mode {
            state: VimState {
                check: Some(reovim_terminal_check),
                execute: reovim_terminal_execute,
            },
            term,
            save_rd: 0,
            close: false,
            got_bsl: false,
            got_bsl_o: false,
            visible: true,
            win_handle: 0,
            cul: false,
            culopt: ptr::null_mut(),
            flags: 0,
            cuc: 0,
            so: 0,
            siso: 0,
        };
        *crate::startup::globals_retired::stop_insert_mode
            .get()
            .cast::<bool>() = false;
        refresh::reovim_terminal_check_size(term);
        let saved = *STATE;
        s.save_rd = *crate::startup::globals_retired::RedrawingDisabled
            .get()
            .cast::<i32>();
        *STATE = 0x80;
        *crate::startup::globals_retired::mapped_ctrl_c
            .get()
            .cast::<i32>() |= 0x80;
        *crate::startup::globals_retired::RedrawingDisabled
            .get()
            .cast::<i32>() = 0;
        reovim_terminal_set_terminal_winopts(&mut s);
        write(term, h.want_cursor, true);
        refresh::reovim_terminal_adjust_topline_cursor(term, buf, 0);
        showmode();
        ui_cursor_shape();
        reovim_terminal_focus(term, true);
        update_tick(h.last_i);
        retain(term);
        autocmd(h.enter);
        may_trigger_modechanged();
        release(term);
        if reovim_terminal_buf(term) == 0 {
            s.close = true;
        }
        state_enter((&raw mut s).cast());
        if !s.got_bsl_o {
            *crate::startup::globals_retired::restart_edit
                .get()
                .cast::<i32>() = 0;
        }
        *STATE = saved;
        *crate::startup::globals_retired::RedrawingDisabled
            .get()
            .cast::<i32>() = s.save_rd;
        if !s.visible {
            ui_busy_stop();
        }
        parse_shape_opt(h.shape);
        reovim_terminal_unset_terminal_winopts(&mut s);
        reovim_terminal_focus(s.term, false);
        update_tick(h.last);
        if current() == s.term && !s.close {
            refresh::reovim_terminal_check_cursor();
        }
        if *crate::startup::globals_retired::restart_edit
            .get()
            .cast::<i32>()
            != 0
        {
            showmode();
        } else {
            unshowmode(true);
        }
        ui_cursor_shape();
        if s.close {
            retain(s.term);
        }
        autocmd(h.leave);
        if s.close {
            release(s.term);
            let handle = reovim_terminal_buf(s.term);
            close_terminal(s.term);
            if handle != 0 {
                do_buffer(h.wipe, h.first, h.forward, handle, 1);
            }
        }
        s.got_bsl_o
    }
}
unsafe extern "C" fn reovim_terminal_check_focus(s: &mut Mode) -> bool {
    unsafe {
        let h = retired::mode_host();
        if current().is_null() {
            return false;
        }
        if s.win_handle
            != read::<i32>(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>(),
                h.win_handle,
            )
        {
            reovim_terminal_unset_terminal_winopts(s);
            reovim_terminal_set_terminal_winopts(s);
        }
        if s.term != current() {
            reovim_terminal_focus(s.term, false);
            if s.close {
                close_terminal(s.term);
                s.close = false;
            }
            s.term = current();
            write(s.term, h.want_cursor, true);
            refresh::reovim_terminal_invalidate_terminal(s.term, -1, -1);
            reovim_terminal_focus(s.term, true);
        }
        true
    }
}
unsafe extern "C" fn reovim_terminal_check(state: *mut VimState) -> i32 {
    unsafe {
        let s = &mut *state.cast::<Mode>();
        let h = retired::mode_host();
        if *crate::startup::globals_retired::stop_insert_mode
            .get()
            .cast::<bool>()
            || !reovim_terminal_check_focus(s)
        {
            return 0;
        }
        refresh::reovim_terminal_check_refresh();
        refresh::reovim_terminal_check_cursor();
        validate_cursor(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Terminal>(),
        );
        retain(s.term);
        if has_event(h.text) && read::<i64>(*CURBUF, h.last_i) != read::<i64>(*CURBUF, h.tick) {
            autocmd(h.text);
            update_tick(h.last_i);
        }
        may_trigger_win_scrolled_resized();
        release(s.term);
        if reovim_terminal_buf(s.term) == 0 {
            s.close = true;
        }
        if !reovim_terminal_check_focus(s) {
            return 0;
        }
        refresh::reovim_terminal_check_cursor();
        validate_cursor(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Terminal>(),
        );
        show_cursor_info_later(false);
        if *crate::startup::globals_retired::must_redraw
            .get()
            .cast::<i32>()
            != 0
        {
            update_screen();
        } else {
            redraw_statuslines();
            if *crate::startup::globals_retired::clear_cmdline
                .get()
                .cast::<bool>()
                || *crate::startup::globals_retired::redraw_cmdline
                    .get()
                    .cast::<bool>()
                || *crate::startup::globals_retired::redraw_mode
                    .get()
                    .cast::<bool>()
            {
                showmode();
            }
        }
        setcursor();
        refresh::reovim_terminal_refresh_cursor(s.term, &raw mut s.visible);
        ui_flush();
        1
    }
}
unsafe extern "C" fn reovim_terminal_execute(state: *mut VimState, key: i32) -> i32 {
    unsafe {
        let s = &mut *state.cast::<Mode>();
        let h = retired::mode_host();
        let mut mask = *crate::startup::globals_retired::mod_mask
            .get()
            .cast::<i32>();
        let k = merge_modifiers(key, &raw mut mask);
        if keys::button(k).is_some() {
            return i32::from(!keys::reovim_terminal_send_mouse_event(s.term, key));
        }
        if k == h.paste {
            paste_repeat(1);
        } else if k == h.event {
            retain(s.term);
            state_handle_k_event();
            release(s.term);
            if reovim_terminal_buf(s.term) == 0 {
                s.close = true;
            }
        } else if k == h.command {
            (h.run_cmd)();
        } else if k == h.lua {
            map_execute_lua(false, false);
        } else if k != h.ignore && k != h.nop {
            match k {
                14 if s.got_bsl => return 0,
                15 if s.got_bsl => {
                    s.got_bsl_o = true;
                    *crate::startup::globals_retired::restart_edit
                        .get()
                        .cast::<i32>() = i32::from(b'I');
                    return 0;
                }
                3 => {
                    *crate::startup::globals_retired::got_int
                        .get()
                        .cast::<bool>() = false
                }
                28 if !s.got_bsl => {
                    s.got_bsl = true;
                    return 1;
                }
                _ => {}
            }
            if reovim_terminal_suspended(s.term) {
                read::<unsafe extern "C" fn(Terminal)>(s.term, h.resume)(read(
                    s.term,
                    retired::transport().data,
                ));
                refresh::reovim_terminal_set_state(s.term, false);
            } else if !reovim_terminal_running(s.term) {
                s.close = true;
                return 0;
            } else {
                s.got_bsl = false;
                keys::reovim_terminal_send_key(s.term, key);
            }
        }
        1
    }
}
