//! Terminal-mode state transitions, window options and terminal input dispatch.
use super::*;
use crate::{
    allocation::xstrdup,
    autocmd::dispatch::direct::has_event,
    cursor::{shape::parse_shape_opt, viewport::validate_cursor},
    input::{
        buffer::{map_execute_lua, paste_repeat},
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
use reovim_state::typed_refs::{BufferTag, FieldOffset, LiveWindow, buf};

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

fn redraw_options(s: &Mode, win: LiveWindow<'_>) {
    let h = retired::mode_host();
    let win = win.as_ptr();
    // SAFETY: `win` is a live `win_T` handle on the main thread and `h.onebuf`/`h.cul`/`h.cuc`/`h.win_flags` are valid offsets.
    unsafe {
        let opts = win.byte_add(h.onebuf);
        let cur_cul = read::<i32>(opts, h.cul) != 0;
        if s.cuc != read::<i32>(opts, h.cuc) {
            redraw_later(win, h.some_valid)
        } else if s.cul != cur_cul || cur_cul && s.flags != read::<u8>(win, h.win_flags) {
            redraw_later(win, h.valid)
        }
    }
}
fn set_terminal_winopts(s: &mut Mode) {
    let Some(live_win) = crate::value::window::host::curwin_live() else {
        return;
    };
    let h = retired::mode_host();
    let win = live_win.as_ptr();
    debug_assert_eq!(s.win_handle, 0);
    s.culopt = ptr::null_mut();
    // SAFETY: `live_win` is a live `win_T` from `curwin_live()`, `h.*` are valid field offsets,
    // and `opts.culopt` is a valid NUL-terminated option string.
    unsafe {
        let opts = win.byte_add(h.onebuf);
        s.win_handle = read(win, h.win_handle);
        s.cul = read::<i32>(opts, h.cul) != 0;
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
    }
    redraw_options(s, live_win);
}
fn reovim_terminal_unset_terminal_winopts(s: &mut Mode) {
    // SAFETY: only `reovim_terminal_enter` builds a `Mode`: `term` is the current buffer's terminal
    // and is freed only through `close` in this mode; the rest is read from live editor state.
    unsafe {
        let h = retired::mode_host();
        let mut opts: Terminal = ptr::null_mut();
        if let Some(win_ref) = reovim_base::window_store::by_handle(s.win_handle) {
            let win = win_ref.as_ptr();
            let b: Terminal = read(win, h.win_buf);
            let handle = reovim_terminal_buf(s.term);
            if read::<i32>(b, h.buf_handle) == handle {
                opts = win.byte_add(h.onebuf);
                if win_valid(win) {
                    redraw_options(s, win_ref.as_live())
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
/// RAII refcount guard keeping a `TermData` alive across autocmds and event dispatch.
struct TermRetainGuard<'a>(requests::LiveTerminal<'a>);

impl<'a> TermRetainGuard<'a> {
    fn new(term: requests::LiveTerminal<'a>) -> Self {
        let off = retired::mode_host().refcount;
        let ptr = term.as_ptr();
        // SAFETY: `term` is a proof-carrying live main-thread `TermData` handle; `off` is its `refcount` field.
        unsafe {
            write(ptr, off, read::<usize>(ptr, off) + 1);
        }
        Self(term)
    }
}

impl Drop for TermRetainGuard<'_> {
    fn drop(&mut self) {
        let off = retired::mode_host().refcount;
        let ptr = self.0.as_ptr();
        // SAFETY: `self.0` was retained in `new` and remains live until `refcount` is decremented.
        unsafe {
            write(ptr, off, read::<usize>(ptr, off) - 1);
        }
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
fn autocmd(event: i32) {
    // SAFETY: `CURBUF` is a live main-thread buffer pointer.
    unsafe {
        crate::autocmd::apply_autocmds(event, ptr::null(), ptr::null(), false, *CURBUF);
    }
}
/// `curbuf->b_last_changedtick_i != buf_get_changedtick(curbuf)`
fn curbuf_changed_since_last_check() -> bool {
    crate::value::window::host::curbuf_live()
        .is_some_and(|b| b.read(buf::LAST_INSERT_TICK) != b.changedtick())
}
/// `curbuf->{seen} = buf_get_changedtick(curbuf)` for `b_last_changedtick_i` (TextChangedT)
/// or `b_last_changedtick` (TextChanged).
fn mark_curbuf_tick_seen(seen: FieldOffset<BufferTag, i64>) {
    if let Some(mut cur_buf) = crate::value::window::host::curbuf_live_mut() {
        let tick = cur_buf.as_ref().changedtick();
        cur_buf.write(seen, tick);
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
        reovim_base::editor_globals::set_stop_insert_mode(false);
        refresh::reovim_terminal_check_size(term);
        let saved = *STATE;
        s.save_rd = reovim_base::editor_globals::redrawing_disabled();
        *STATE = 0x80;
        reovim_base::editor_globals::set_mapped_ctrl_c(
            reovim_base::editor_globals::mapped_ctrl_c() | 0x80,
        );
        reovim_base::editor_globals::set_redrawing_disabled(0);
        set_terminal_winopts(&mut s);
        write(term, h.want_cursor, true);
        refresh::reovim_terminal_adjust_topline_cursor(term, buf, 0);
        showmode();
        ui_cursor_shape();
        reovim_terminal_focus(requests::LiveTerminal::from_raw(term), true);
        mark_curbuf_tick_seen(buf::LAST_INSERT_TICK);
        {
            let _retain = TermRetainGuard::new(requests::LiveTerminal::from_raw(term));
            autocmd(h.enter);
            may_trigger_modechanged();
        }
        if reovim_terminal_buf(term) == 0 {
            s.close = true;
        }
        state_enter((&raw mut s).cast());
        if !s.got_bsl_o {
            reovim_base::editor_globals::set_restart_edit(0);
        }
        *STATE = saved;
        reovim_base::editor_globals::set_redrawing_disabled(s.save_rd);
        if !s.visible {
            ui_busy_stop();
        }
        parse_shape_opt(h.shape);
        reovim_terminal_unset_terminal_winopts(&mut s);
        reovim_terminal_focus(requests::LiveTerminal::from_raw(s.term), false);
        mark_curbuf_tick_seen(buf::LAST_TICK);
        if current() == s.term && !s.close {
            refresh::reovim_terminal_check_cursor();
        }
        if reovim_base::editor_globals::restart_edit() != 0 {
            showmode();
        } else {
            unshowmode(true);
        }
        ui_cursor_shape();
        let _leave_retain = s
            .close
            .then(|| TermRetainGuard::new(requests::LiveTerminal::from_raw(s.term)));
        autocmd(h.leave);
        drop(_leave_retain);
        if s.close {
            let handle = reovim_terminal_buf(s.term);
            close_terminal(s.term);
            if handle != 0 {
                do_buffer(h.wipe, h.first, h.forward, handle, 1);
            }
        }
        s.got_bsl_o
    }
}
fn reovim_terminal_check_focus(s: &mut Mode) -> bool {
    // SAFETY: only `reovim_terminal_enter` builds a `Mode`: `term` is the current buffer's terminal
    // and is freed only through `close` in this mode; the rest is read from live editor state.
    unsafe {
        let h = retired::mode_host();
        if current().is_null() {
            return false;
        }
        if s.win_handle
            != crate::value::window::host::curwin_live()
                .map_or(0, |w| w.read(reovim_base::typed_refs::win::HANDLE))
        {
            reovim_terminal_unset_terminal_winopts(s);
            set_terminal_winopts(s);
        }
        if s.term != current() {
            reovim_terminal_focus(requests::LiveTerminal::from_raw(s.term), false);
            if s.close {
                close_terminal(s.term);
                s.close = false;
            }
            s.term = current();
            write(s.term, h.want_cursor, true);
            refresh::reovim_terminal_invalidate_terminal(s.term, -1, -1);
            reovim_terminal_focus(requests::LiveTerminal::from_raw(s.term), true);
        }
        true
    }
}
unsafe extern "C" fn reovim_terminal_check(state: *mut VimState) -> i32 {
    unsafe {
        let s = &mut *state.cast::<Mode>();
        let h = retired::mode_host();
        if reovim_base::editor_globals::stop_insert_mode() || !reovim_terminal_check_focus(s) {
            return 0;
        }
        refresh::reovim_terminal_check_refresh();
        refresh::reovim_terminal_check_cursor();
        let curwin =
            crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
        validate_cursor(curwin);
        {
            let _retain = TermRetainGuard::new(requests::LiveTerminal::from_raw(s.term));
            if has_event(h.text) && curbuf_changed_since_last_check() {
                autocmd(h.text);
                mark_curbuf_tick_seen(buf::LAST_INSERT_TICK);
            }
            may_trigger_win_scrolled_resized();
        }
        if reovim_terminal_buf(s.term) == 0 {
            s.close = true;
        }
        if !reovim_terminal_check_focus(s) {
            return 0;
        }
        refresh::reovim_terminal_check_cursor();
        let curwin =
            crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
        validate_cursor(curwin);
        show_cursor_info_later(false);
        if reovim_base::editor_globals::must_redraw() != 0 {
            update_screen();
        } else {
            redraw_statuslines();
            if reovim_base::editor_globals::clear_cmdline()
                || reovim_base::editor_globals::redraw_cmdline()
                || reovim_base::editor_globals::redraw_mode()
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
        let mut mask = reovim_base::editor_globals::mod_mask();
        let k = reovim_base::key_text::merge_ctrl_modifiers(key, &mut mask);
        if keys::button(k).is_some() {
            return i32::from(!keys::reovim_terminal_send_mouse_event(s.term, key));
        }
        if k == h.paste {
            paste_repeat(1);
        } else if k == h.event {
            {
                let _retain = TermRetainGuard::new(requests::LiveTerminal::from_raw(s.term));
                state_handle_k_event();
            }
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
                    reovim_base::editor_globals::set_restart_edit(i32::from(b'I'));
                    return 0;
                }
                3 => {
                    reovim_base::editor_globals::set_got_int(false);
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
