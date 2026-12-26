//! Terminal-mode state transitions, window options and terminal input dispatch.
use super::{
    record::{TermData, TermRetainGuard},
    retired::{
        DOBUF_FIRST, DOBUF_WIPE, EVENT_TERMENTER, EVENT_TERMLEAVE, EVENT_TEXTCHANGEDT, FORWARD,
        K_COMMAND, K_CULOPT_FLAG_NUMBER, K_EVENT, K_IGNORE, K_LUA, K_NOP, K_PASTE_START,
        SHAPE_CURSOR, UPD_SOME_VALID, UPD_VALID,
    },
    *,
};
use crate::{
    allocation::xstrdup,
    autocmd::dispatch::direct::has_event,
    cursor::{shape::parse_shape_opt, viewport::validate_cursor_win},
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
    value::window::{
        WIN_ONEBUF_OPTIONS, control::win_valid, frame::direct::may_trigger_win_scrolled_resized,
        host,
    },
};
use reovim_base::live_state::{mode_state, replace_mode_state};
use reovim_state::typed_refs::{
    BufferTag, FieldOffset, LiveWindow, LiveWindowMut, WinInfoTag, WindowTag, buf, win, wininfo,
};
use std::{mem::ManuallyDrop, rc::Rc};

/// `'cursorlineopt'` in the options block.
const WO_CULOPT: usize = 240;
const WIN_CULOPT: FieldOffset<WindowTag, *mut u8> =
    FieldOffset::new(WIN_ONEBUF_OPTIONS + WO_CULOPT);

/// The options of the window that terminal mode changes.
#[derive(Clone, Copy, Default)]
struct WinOptions {
    cul: i32,
    cuc: i32,
    so: i64,
    siso: i64,
}

/// The text of a string option that no option has, freed with this value.
struct OptionText(*mut u8);

impl OptionText {
    fn number() -> Self {
        // SAFETY: copies a literal.
        Self(unsafe { xstrdup(c"number".as_ptr().cast()) }.cast())
    }

    /// Gives the text to an option that has `old` now.
    fn replace(self, old: *mut u8) -> (*mut u8, Self) {
        (ManuallyDrop::new(self).0, Self(old))
    }
}

impl Drop for OptionText {
    fn drop(&mut self) {
        // SAFETY: the text was taken out of its option or made by `number`.
        unsafe { free_string_option(self.0) };
    }
}

/// What [`set_terminal_winopts`] changed, to be put back.
struct SavedOptions {
    win_handle: i32,
    options: WinOptions,
    /// The own value of `'cursorlineopt'`, when `number` took its place.
    culopt: Option<OptionText>,
    culopt_flags: u8,
}

// The native state loop sees the VimState prefix. Terminal mode owns the enclosing state.
#[repr(C)]
struct Mode {
    state: VimState,
    term: Rc<TermData>,
    save_rd: i32,
    close: bool,
    got_bsl: bool,
    got_bsl_o: bool,
    visible: bool,
    saved: Option<SavedOptions>,
}

/// Where a wininfo keeps an option that a window has at `field`.
const fn in_info<T>(field: FieldOffset<WindowTag, T>) -> FieldOffset<WinInfoTag, T> {
    FieldOffset::new(wininfo::OPTIONS.offset() + field.offset() - WIN_ONEBUF_OPTIONS)
}

fn redraw_options(saved: &SavedOptions, win: LiveWindow<'_>) {
    let cul = win.read(win::CURSORLINE) != 0;
    if saved.options.cuc != win.read(win::CURSORCOLUMN) {
        redraw_later(win, UPD_SOME_VALID);
    } else if (saved.options.cul != 0) != cul
        || cul && saved.culopt_flags != win.read(win::CURSORLINE_FLAGS)
    {
        redraw_later(win, UPD_VALID);
    }
}
fn set_terminal_winopts() -> Option<SavedOptions> {
    let mut curwin = host::curwin_live_mut()?;
    let mut saved = SavedOptions {
        win_handle: curwin.read(win::HANDLE),
        options: WinOptions {
            cul: curwin.read(win::CURSORLINE),
            cuc: curwin.read(win::CURSORCOLUMN),
            so: curwin.read(win::SCROLLOFF),
            siso: curwin.read(win::SIDESCROLLOFF),
        },
        culopt: None,
        culopt_flags: curwin.read(win::CURSORLINE_FLAGS),
    };
    if saved.options.cul != 0 && saved.culopt_flags & K_CULOPT_FLAG_NUMBER != 0 {
        if curwin.read_cstr(WIN_CULOPT) != Some(c"number") {
            let (text, own) = OptionText::number().replace(curwin.read(WIN_CULOPT));
            curwin.write(WIN_CULOPT, text);
            saved.culopt = Some(own);
        }
        curwin.write(win::CURSORLINE_FLAGS, K_CULOPT_FLAG_NUMBER);
    } else {
        curwin.write(win::CURSORLINE, 0);
    }
    curwin.write(win::CURSORCOLUMN, 0);
    curwin.write(win::SCROLLOFF, 0);
    curwin.write(win::SIDESCROLLOFF, 0);
    redraw_options(&saved, curwin.as_ref());
    Some(saved)
}
fn window_by_handle<'a>(handle: i32) -> Option<LiveWindowMut<'a>> {
    let window = reovim_base::window_store::by_handle(handle)?;
    // SAFETY: a listed window lives until it is closed, on the main thread.
    Some(unsafe { window.as_live_mut() })
}
/// Puts the options back: in the window, or in what the window remembers of the terminal buffer when
/// it shows another one now.
fn unset_terminal_winopts(term: &TermData, mut saved: SavedOptions) {
    let mut culopt = saved.culopt.take();
    let options = saved.options;
    let number = reovim_base::buffer_store::BufferNumber::from(term.buf_handle.get());
    if let Some(mut window) = window_by_handle(saved.win_handle) {
        // A terminal without a buffer has handle 0, which no window shows.
        if number.names(window.as_ref().buffer()) {
            if win_valid(window.as_ptr()) {
                redraw_options(&saved, window.as_ref());
            }
            window.write(win::CURSORLINE_FLAGS, saved.culopt_flags);
            if let Some(own) = culopt.take() {
                let (text, _number) = own.replace(window.read(WIN_CULOPT));
                window.write(WIN_CULOPT, text);
            }
            window.write(win::CURSORLINE, options.cul);
            window.write(win::CURSORCOLUMN, options.cuc);
            window.write(win::SCROLLOFF, options.so);
            window.write(win::SIDESCROLLOFF, options.siso);
        } else if let Some(buffer) = number.get() {
            let mut found = false;
            refresh::for_each_info(buffer, |mut info| {
                if found
                    || info.read(wininfo::WINDOW) != window.as_ptr()
                    || !info.read(wininfo::OPTSET)
                {
                    return;
                }
                found = true;
                if let Some(own) = culopt.take() {
                    let (text, _number) = own.replace(info.read(in_info(WIN_CULOPT)));
                    info.write(in_info(WIN_CULOPT), text);
                }
                info.write(in_info(win::CURSORLINE), options.cul);
                info.write(in_info(win::CURSORCOLUMN), options.cuc);
                info.write(in_info(win::SCROLLOFF), options.so);
                info.write(in_info(win::SIDESCROLLOFF), options.siso);
            });
        }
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
/// Terminal mode for the terminal of the current buffer. True when CTRL-\ CTRL-O ended it.
pub(crate) fn reovim_terminal_enter() -> bool {
    let (Some(term), Some(buffer)) = (current(), host::curbuf_live()) else {
        return false;
    };
    // Its keys are written to the job.
    let _script = reovim_base::own_work::Script::runs();
    reovim_base::editor_globals::set_stop_insert_mode(false);
    refresh::check_size(&term);
    let save_rd = reovim_base::editor_globals::redrawing_disabled();
    let save_state = replace_mode_state(0x80);
    reovim_base::editor_globals::set_mapped_ctrl_c(
        reovim_base::editor_globals::mapped_ctrl_c() | 0x80,
    );
    reovim_base::editor_globals::set_redrawing_disabled(0);
    let mut s = Mode {
        state: VimState {
            check: Some(reovim_terminal_check),
            execute: reovim_terminal_execute,
        },
        saved: set_terminal_winopts(),
        term,
        save_rd,
        close: false,
        got_bsl: false,
        got_bsl_o: false,
        visible: true,
    };
    s.term.pending_cursor.set(true);
    refresh::reovim_terminal_adjust_topline_cursor(&s.term, buffer, 0);
    showmode();
    ui_cursor_shape();
    reovim_terminal_focus(&s.term, true);
    mark_curbuf_tick_seen(buf::LAST_INSERT_TICK);
    {
        let _retain = TermRetainGuard::new(&s.term);
        autocmd(EVENT_TERMENTER);
        may_trigger_modechanged();
    }
    if s.term.buf_handle.get() == 0 {
        s.close = true;
    }
    // SAFETY: `state` is the first field of the `repr(C)` `Mode`, whose handlers cast it back.
    unsafe { state_enter((&raw mut s).cast()) };
    if !s.got_bsl_o {
        reovim_base::editor_globals::set_restart_edit(0);
    }
    replace_mode_state(save_state);
    reovim_base::editor_globals::set_redrawing_disabled(s.save_rd);
    if !s.visible {
        ui_busy_stop();
    }
    parse_shape_opt(SHAPE_CURSOR);
    leave(s)
}
/// The end of [`reovim_terminal_enter`], after its loop.
fn leave(mut s: Mode) -> bool {
    let term = &s.term;
    if let Some(saved) = s.saved.take() {
        unset_terminal_winopts(term, saved);
    }
    reovim_terminal_focus(term, false);
    mark_curbuf_tick_seen(buf::LAST_TICK);
    if !s.close && current().is_some_and(|cur| Rc::ptr_eq(&cur, term)) {
        refresh::reovim_terminal_check_cursor(term);
    }
    if reovim_base::editor_globals::restart_edit() != 0 {
        showmode();
    } else {
        unshowmode(true);
    }
    ui_cursor_shape();
    {
        let _retain = s.close.then(|| TermRetainGuard::new(term));
        autocmd(EVENT_TERMLEAVE);
    }
    if s.close {
        let handle = term.buf_handle.get();
        term.close_job();
        if handle != 0 {
            do_buffer(DOBUF_WIPE, DOBUF_FIRST, FORWARD, handle, 1);
        }
    }
    s.got_bsl_o
}
/// Follows the current window and buffer. False when the buffer is no terminal.
fn check_focus(s: &mut Mode) -> bool {
    let Some(cur) = current() else {
        return false;
    };
    let curwin = host::curwin_live().map_or(0, |win| win.read(win::HANDLE));
    if s.saved.as_ref().map_or(0, |saved| saved.win_handle) != curwin {
        if let Some(saved) = s.saved.take() {
            unset_terminal_winopts(&s.term, saved);
        }
        s.saved = set_terminal_winopts();
    }
    if !Rc::ptr_eq(&s.term, &cur) {
        reovim_terminal_focus(&s.term, false);
        if s.close {
            s.term.close_job();
            s.close = false;
        }
        s.term = cur;
        s.term.pending_cursor.set(true);
        refresh::reovim_terminal_invalidate_terminal(&s.term, -1, -1);
        reovim_terminal_focus(&s.term, true);
    }
    true
}
unsafe extern "C" fn reovim_terminal_check(state: *mut VimState) -> i32 {
    // SAFETY: `reovim_terminal_enter` passes its `Mode` to the state loop.
    i32::from(check(unsafe { &mut *state.cast::<Mode>() }))
}
unsafe extern "C" fn reovim_terminal_execute(state: *mut VimState, key: i32) -> i32 {
    // SAFETY: as in `reovim_terminal_check`.
    i32::from(execute(unsafe { &mut *state.cast::<Mode>() }, key))
}
/// Before each key: refreshes, runs the pending events and redraws. False ends terminal mode.
fn check(s: &mut Mode) -> bool {
    if reovim_base::editor_globals::stop_insert_mode() || !check_focus(s) {
        return false;
    }
    refresh::reovim_terminal_check_refresh();
    check_current_cursor();
    {
        let _retain = TermRetainGuard::new(&s.term);
        if has_event(EVENT_TEXTCHANGEDT) && curbuf_changed_since_last_check() {
            autocmd(EVENT_TEXTCHANGEDT);
            mark_curbuf_tick_seen(buf::LAST_INSERT_TICK);
        }
        may_trigger_win_scrolled_resized();
    }
    if s.term.buf_handle.get() == 0 {
        s.close = true;
    }
    if !check_focus(s) {
        return false;
    }
    check_current_cursor();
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
    refresh::reovim_terminal_refresh_cursor(&s.term, &mut s.visible);
    ui_flush();
    true
}
fn check_current_cursor() {
    if let Some(term) = current() {
        refresh::reovim_terminal_check_cursor(&term);
    }
    validate_cursor_win(host::curwin());
}
/// Handles one key. False ends terminal mode.
fn execute(s: &mut Mode, key: i32) -> bool {
    let mut mask = reovim_base::editor_globals::mod_mask();
    let k = reovim_base::key_text::merge_ctrl_modifiers(key, &mut mask);
    if keys::button(k).is_some() {
        return !keys::reovim_terminal_send_mouse_event(&s.term, key);
    }
    match k {
        K_PASTE_START => paste_repeat(1),
        K_EVENT => {
            {
                let _retain = TermRetainGuard::new(&s.term);
                state_handle_k_event();
            }
            if s.term.buf_handle.get() == 0 {
                s.close = true;
            }
        }
        K_COMMAND => {
            let keys = &reovim_state::key_lines::CommandKeys;
            crate::command::commandline::run_lines(None, Some(keys), 0);
        }
        K_LUA => {
            map_execute_lua(false, false);
        }
        K_IGNORE | K_NOP => {}
        _ => return execute_typed(s, k, key),
    }
    true
}
/// Handles a key that is for the job, or that ends terminal mode.
fn execute_typed(s: &mut Mode, k: i32, key: i32) -> bool {
    match k {
        14 if s.got_bsl => return false,
        15 if s.got_bsl => {
            s.got_bsl_o = true;
            reovim_base::editor_globals::set_restart_edit(i32::from(b'I'));
            return false;
        }
        3 => reovim_base::editor_globals::set_got_int(false),
        28 if !s.got_bsl => {
            s.got_bsl = true;
            return true;
        }
        _ => {}
    }
    if s.term.suspended.get() {
        s.term.resume_job();
        refresh::set_suspended(&s.term, false);
    } else if !s.term.running() {
        s.close = true;
        return false;
    } else {
        s.got_bsl = false;
        keys::reovim_terminal_send_key(&s.term, key);
    }
    true
}
