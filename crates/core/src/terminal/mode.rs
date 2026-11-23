//! Terminal-mode state transitions, window options and terminal input dispatch.
use super::*;
use crate::{allocation::reovim_xstrdup, input::state::VimState};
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
struct Layout {
    win_handle: usize,
    win_buf: usize,
    onebuf: usize,
    win_flags: usize,
    cul: usize,
    culopt: usize,
    cuc: usize,
    so: usize,
    siso: usize,
    buf_handle: usize,
    info_count: usize,
    info_items: usize,
    info_win: usize,
    info_valid: usize,
    info_opt: usize,
    tick: usize,
    last_i: usize,
    last: usize,
    refcount: usize,
    destroy: usize,
    close: usize,
    resume: usize,
    want_cursor: usize,
    number: u8,
    valid: i32,
    some_valid: i32,
    shape: i32,
    enter: i32,
    leave: i32,
    text: i32,
    wipe: i32,
    first: i32,
    forward: i32,
    paste: i32,
    event: i32,
    command: i32,
    lua: i32,
    ignore: i32,
    nop: i32,
    run_cmd: unsafe extern "C" fn(),
}
unsafe extern "C" {
    static reovim_terminal_mode: Layout;
    static mut curwin: Terminal;
    static mut RedrawingDisabled: i32;
    static mut mapped_ctrl_c: i32;
    static mut restart_edit: i32;
    static mut stop_insert_mode: bool;
    static mut got_int: bool;
    static mut mod_mask: i32;
    static mut must_redraw: i32;
    static mut clear_cmdline: bool;
    static mut redraw_cmdline: bool;
    static mut redraw_mode: bool;
    fn redraw_later(win: Terminal, kind: i32);
    fn win_valid(win: Terminal) -> bool;
    fn free_string_option(s: *mut u8);
    fn showmode() -> i32;
    fn unshowmode(force: bool);
    fn ui_cursor_shape();
    fn ui_busy_stop();
    fn ui_flush();
    fn parse_shape_opt(kind: i32) -> *const u8;
    fn may_trigger_modechanged();
    fn may_trigger_win_scrolled_resized();
    fn has_event(ev: i32) -> bool;
    fn state_enter(s: *mut VimState);
    fn state_handle_k_event();
    fn do_buffer(action: i32, start: i32, dir: i32, count: i32, force: i32) -> i32;
    fn validate_cursor(win: Terminal);
    fn show_cursor_info_later(force: bool);
    fn update_screen() -> i32;
    fn redraw_statuslines();
    fn setcursor();
    fn merge_modifiers(k: i32, m: *mut i32) -> i32;
    fn paste_repeat(n: i32);
    fn map_execute_lua(repeat: bool, discard: bool) -> bool;
}
unsafe extern "C-unwind" {
    fn apply_autocmds(
        event: i32,
        name: *const core::ffi::c_char,
        io: *const core::ffi::c_char,
        force: bool,
        buf: Terminal,
    ) -> bool;
}

unsafe fn redraw_options(s: &Mode, win: Terminal) {
    unsafe {
        let h = &reovim_terminal_mode;
        let opts = win.byte_add(h.onebuf);
        let cur_cul = read::<i32>(opts, h.cul) != 0;
        if s.cuc != read::<i32>(opts, h.cuc) {
            redraw_later(win, h.some_valid)
        } else if s.cul != cur_cul || cur_cul && s.flags != read::<u8>(win, h.win_flags) {
            redraw_later(win, h.valid)
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_set_terminal_winopts(s: &mut Mode) {
    unsafe {
        let h = &reovim_terminal_mode;
        let win = curwin;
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
                write(
                    opts,
                    h.culopt,
                    reovim_xstrdup(c"number".as_ptr().cast(), &raw const reovim_allocation_host),
                );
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_unset_terminal_winopts(s: &mut Mode) {
    unsafe {
        let h = &reovim_terminal_mode;
        let win = reovim_api_helpers_host.find_window(s.win_handle);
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
                let buf = reovim_api_helpers_host.find_buffer(handle);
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
        let off = reovim_terminal_mode.refcount;
        write(term, off, read::<usize>(term, off) + 1);
    }
}
unsafe fn release(term: Terminal) {
    unsafe {
        let off = reovim_terminal_mode.refcount;
        write(term, off, read::<usize>(term, off) - 1);
    }
}
unsafe fn close_terminal(term: Terminal) {
    unsafe {
        let h = &reovim_terminal_mode;
        write(term, h.destroy, true);
        read::<unsafe extern "C" fn(Terminal)>(term, h.close)(read(
            term,
            reovim_terminal_transport.data,
        ));
    }
}
unsafe fn autocmd(event: i32) {
    unsafe {
        apply_autocmds(event, ptr::null(), ptr::null(), false, curbuf);
    }
}
unsafe fn update_tick(off: usize) {
    unsafe {
        write(curbuf, off, read::<i64>(curbuf, reovim_terminal_mode.tick));
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_enter() -> bool {
    unsafe {
        let h = &reovim_terminal_mode;
        let buf = curbuf;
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
        stop_insert_mode = false;
        refresh::reovim_terminal_check_size(term);
        let saved = State;
        s.save_rd = RedrawingDisabled;
        State = 0x80;
        mapped_ctrl_c |= 0x80;
        RedrawingDisabled = 0;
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
            restart_edit = 0;
        }
        State = saved;
        RedrawingDisabled = s.save_rd;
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
        if restart_edit != 0 {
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_check_focus(s: &mut Mode) -> bool {
    unsafe {
        let h = &reovim_terminal_mode;
        if current().is_null() {
            return false;
        }
        if s.win_handle != read::<i32>(curwin, h.win_handle) {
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_check(state: *mut VimState) -> i32 {
    unsafe {
        let s = &mut *state.cast::<Mode>();
        let h = &reovim_terminal_mode;
        if stop_insert_mode || !reovim_terminal_check_focus(s) {
            return 0;
        }
        refresh::reovim_terminal_check_refresh();
        refresh::reovim_terminal_check_cursor();
        validate_cursor(curwin);
        retain(s.term);
        if has_event(h.text) && read::<i64>(curbuf, h.last_i) != read::<i64>(curbuf, h.tick) {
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
        validate_cursor(curwin);
        show_cursor_info_later(false);
        if must_redraw != 0 {
            update_screen();
        } else {
            redraw_statuslines();
            if clear_cmdline || redraw_cmdline || redraw_mode {
                showmode();
            }
        }
        setcursor();
        refresh::reovim_terminal_refresh_cursor(s.term, &raw mut s.visible);
        ui_flush();
        1
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_execute(state: *mut VimState, key: i32) -> i32 {
    unsafe {
        let s = &mut *state.cast::<Mode>();
        let h = &reovim_terminal_mode;
        let mut mask = mod_mask;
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
                    restart_edit = i32::from(b'I');
                    return 0;
                }
                3 => got_int = false,
                28 if !s.got_bsl => {
                    s.got_bsl = true;
                    return 1;
                }
                _ => {}
            }
            if reovim_terminal_suspended(s.term) {
                read::<unsafe extern "C" fn(Terminal)>(s.term, h.resume)(read(
                    s.term,
                    reovim_terminal_transport.data,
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
