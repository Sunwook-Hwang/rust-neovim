//! :all visits existing tabs and windows before opening the missing argument files.
use super::{current_args, retired};
use crate::{
    autocmd::context::reovim_autocmd_is_window,
    command::{
        buffer_commands::{modifier_tab, reovim_cmd_autowrite, set_modifier_tab},
        file_edit::reovim_do_ecmd,
    },
    storage::buffer::buffer_empty_live,
    value::window::{
        control::reovim_win_valid,
        frame::{buf_hide, win_close, win_enter_ext, win_split},
        goto_tabpage_tp, host, lastwin_nofloating, reovim_win_move_after, tabpage_index,
    },
};
use core::ptr;
use reovim_base::arena::{TabpageId, WindowId};
use reovim_base::arglist::Args;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::{
    editor_globals, live_state, option_values, tabpage_store,
    typed_refs::{LiveBuffer, LiveWindow, buf, win},
};
use reovim_features::ex_command::ExCommand;

/// `:drop` uses the windows that it finds in any tab page, and closes none.
const CMD_DROP: i32 = 130;

struct State {
    args: Args,
    tab: i32,
    keep_tabs: bool,
    force: bool,
    use_firstwin: bool,
    /// For each argument how good the window that shows it is, 0 without one.
    opened: Vec<u8>,
    new_win: Option<WindowId>,
    new_tab: Option<TabpageId>,
}

impl State {
    /// The argument index of a window that shows none of the arguments.
    fn no_argument(&self) -> i32 {
        self.opened.len() as i32
    }
}

fn starting_window<'a>() -> Option<LiveWindow<'a>> {
    live_state::last_window()
        .filter(|last| last.is_floating())
        .or_else(live_state::first_window)
}

/// The window to look at after `win`: floating windows are walked backwards, then the others from
/// the first one on.
fn next_window<'a>(win: LiveWindow<'a>) -> Option<LiveWindow<'a>> {
    if win.is_floating() {
        win.prev()
            .filter(|prev| prev.is_floating())
            .or_else(|| live_state::windows().next())
    } else {
        win.next().filter(|next| !next.is_floating())
    }
}

/// The window `id` when it is one of the current tab page.
fn window_here<'a>(id: Option<WindowId>) -> Option<LiveWindow<'a>> {
    id?.live()
        .filter(|window| reovim_win_valid(window.as_ptr()))
}

fn enter(window: Option<LiveWindow<'_>>) {
    win_enter_ext(window, 8 | 16);
}

fn set_arg_index(window: Option<WindowId>, index: i32) {
    if let Some(mut window) = window.and_then(WindowId::live_mut) {
        window.write(win::ARG_INDEX, index);
    }
}

/// Whether `:all` can leave `window` with `buffer` open.
fn is_candidate(s: &State, window: LiveWindow<'_>, buffer: LiveBuffer<'_>) -> bool {
    !buffer.read(buf::FULL_NAME).is_null()
        && (s.keep_tabs
            || (buffer.read(buf::WINDOWS) <= 1
                && window.read(win::WIDTH) == host::columns_val()
                && (!window.is_floating() || reovim_autocmd_is_window(window.as_ptr()))))
}

/// The index of the argument that `window` is to show, [`State::no_argument`] when it is to close.
fn mark_window(s: &mut State, window: LiveWindow<'_>, buffer: LiveBuffer<'_>, weight: u8) -> i32 {
    let none = s.no_argument();
    if !is_candidate(s, window, buffer) {
        return none;
    }
    let Some(index) = (0..none).find(|&i| super::index::matches_buffer(&s.args, i, buffer)) else {
        return none;
    };
    let slot = &mut s.opened[index as usize];
    let is_better = weight > *slot;
    if is_better {
        *slot = weight;
        if index == 0 {
            set_arg_index(s.new_win, none);
            s.new_win = window.id();
            s.new_tab = live_state::current_tab();
        }
    }
    let args = window.args();
    if args.as_ref() != Some(&s.args)
        && let Some(mut window) = window.id().and_then(WindowId::live_mut)
    {
        if let Some(args) = args {
            retired::unlink(&args);
        }
        window.set_args(&s.args);
        s.args.share();
    }
    if !is_better && s.keep_tabs {
        none
    } else {
        index
    }
}

/// Closes `window`, whose file is not an argument, and returns the window to look at after it: `next`,
/// or the first one when autocommands changed the windows.
fn close_unused<'a>(
    s: &mut State,
    window: LiveWindow<'_>,
    buffer: LiveBuffer<'_>,
    next: Option<WindowId>,
) -> Option<LiveWindow<'a>> {
    let is_changed = host::is_buffer_changed;
    if !buf_hide(Some(buffer)) && buffer.read(buf::WINDOWS) <= 1 && is_changed(buffer) {
        let (id, number) = (window.id(), BufferNumber::of(buffer));
        // SAFETY: the buffer is live, it is that of an open window.
        unsafe { reovim_cmd_autowrite(buffer.as_ptr(), false) };
        if window_here(id).is_none() || !number.is_live() {
            return starting_window();
        }
    }
    if live_state::is_only_window() && (tabpage_store::count() == 1 || s.tab == 0) {
        s.use_firstwin = true;
        return next.and_then(WindowId::live);
    }
    let free = !buf_hide(Some(buffer)) && !is_changed(buffer);
    win_close(Some(window), free, false);
    window_here(next).or_else(starting_window)
}

fn visit_windows(s: &mut State) {
    let original_win = live_state::current_window().and_then(LiveWindow::id);
    let original_tab = live_state::current_tab();
    if s.tab > 0 {
        goto_tabpage_tp(tabpage_store::first(), true, true);
    }
    editor_globals::set_tabpage_move_disallowed(editor_globals::tabpage_move_disallowed() + 1);
    loop {
        let next_tab = live_state::current_tab().and_then(TabpageId::next);
        let mut at = starting_window();
        while let Some(window) = at {
            let next = next_window(window).and_then(LiveWindow::id);
            at = next.and_then(WindowId::live);
            let Some(buffer) = window.buffer() else {
                continue;
            };
            let in_original =
                live_state::current_tab() == original_tab.and_then(TabpageId::in_place);
            let is_original = in_original && window.id() == original_win;
            let weight = 1 + u8::from(in_original) + u8::from(is_original);
            let index = mark_window(s, window, buffer, weight);
            set_arg_index(window.id(), index);
            let can_close = index == s.no_argument()
                && !s.keep_tabs
                && (buf_hide(Some(buffer))
                    || s.force
                    || buffer.read(buf::WINDOWS) > 1
                    || !host::is_buffer_changed(buffer));
            if can_close {
                at = close_unused(s, window, buffer, next);
            }
        }
        if s.tab == 0 || next_tab.is_none() {
            break;
        }
        let next_tab = next_tab
            .and_then(TabpageId::listed_in_place)
            .or_else(tabpage_store::first);
        goto_tabpage_tp(next_tab, true, true);
    }
    editor_globals::set_tabpage_move_disallowed(editor_globals::tabpage_move_disallowed() - 1);
}

/// Goes to the window that shows the argument `index`, or moves it behind the current one. `false`
/// when the windows are not where they were.
fn move_open(s: &mut State, index: i32) -> bool {
    let current = live_state::current_window();
    if current.is_some_and(|window| window.read(win::ARG_INDEX) == index) {
        return true;
    }
    let Some(window) = live_state::windows().find(|window| window.read(win::ARG_INDEX) == index)
    else {
        return true;
    };
    if s.keep_tabs {
        s.new_win = window.id();
        s.new_tab = live_state::current_tab();
    } else if !window.is_floating() {
        let parent = |window: LiveWindow<'_>| window.frame().and_then(|frame| frame.parent());
        if parent(window) != current.and_then(parent) {
            retired::all_error(false);
            return false;
        }
        // SAFETY: both windows are open.
        unsafe { reovim_win_move_after(window.as_ptr(), live_state::current_window_ptr()) };
    }
    true
}

/// Edits the argument `index` in the current window.
fn edit_argument(s: &mut State, index: i32) {
    let Some(window) = live_state::current_window() else {
        return;
    };
    set_arg_index(window.id(), index);
    if index == 0 {
        s.new_win = window.id();
        s.new_tab = live_state::current_tab();
    }
    let name = s.args.shown_name(index).unwrap_or_default();
    let buffer = window.buffer();
    let hide = buf_hide(buffer) || buffer.is_some_and(host::is_buffer_changed);
    // SAFETY: the name is this function's own, and the window is the current one.
    unsafe {
        reovim_do_ecmd(
            0,
            name.as_ptr().cast_mut().cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            4 | i32::from(hide),
            window.as_ptr(),
        )
    };
}

fn open_windows(s: &mut State, count: i32) {
    let tab_drop_empty = s.keep_tabs
        && live_state::current_buffer().is_some_and(|buffer| {
            buffer_empty_live(buffer)
                && buffer.read(buf::WINDOWS) == 1
                && buffer.read(buf::FULL_NAME).is_null()
                && buffer.read(buf::CHANGED) == 0
        });
    if tab_drop_empty {
        s.use_firstwin = true;
    }
    let mut split_ok = true;
    for i in 0..count {
        if editor_globals::got_int() {
            break;
        }
        if s.args.is_global() && i == s.args.len() - 1 {
            editor_globals::set_arg_had_last(true);
        }
        let fills_empty_tab = tab_drop_empty && i == count - 1;
        let mut stop = false;
        if s.opened[i as usize] > 0 {
            stop = !move_open(s, i);
        } else if split_ok {
            if fills_empty_tab {
                editor_globals::add_autocmd_no_enter(-1);
            }
            if s.use_firstwin {
                editor_globals::add_autocmd_no_leave(-1);
            } else {
                let equal = option_values::EQUALALWAYS.get();
                option_values::EQUALALWAYS.set(true);
                split_ok = win_split(0, 0x41) != 0;
                option_values::EQUALALWAYS.set(equal);
                if !split_ok {
                    continue;
                }
            }
            edit_argument(s, i);
            if fills_empty_tab {
                editor_globals::add_autocmd_no_enter(1);
            }
            if s.use_firstwin {
                editor_globals::add_autocmd_no_leave(1);
            }
            s.use_firstwin = false;
        }
        crate::upcalls_edit::reovim_upcall_l5i_os_breakcheck();
        if s.tab > 0 && i64::from(tabpage_index(None)) <= option_values::TABPAGEMAX.get() {
            set_modifier_tab(9999);
        }
        if stop {
            break;
        }
    }
}

fn go_to_listed_tab(tab: Option<TabpageId>) {
    if let Some(tab) = tab.and_then(TabpageId::listed_in_place) {
        goto_tabpage_tp(Some(tab), true, true);
    }
}

fn open_all(count: i32, force: bool, keep_tabs: bool) {
    let locked = super::arglist_locked();
    if editor_globals::cmdwin_type() != 0 {
        retired::all_error(true);
        return;
    }
    let Some(args) = current_args().filter(|args| !args.is_empty()) else {
        return;
    };
    crate::upcalls_edit::reovim_upcall_l5e_m_setpcmark();
    let len = args.len();
    args.share();
    let mut s = State {
        opened: vec![0u8; len as usize],
        args,
        tab: modifier_tab(),
        keep_tabs,
        force,
        use_firstwin: false,
        new_win: None,
        new_tab: None,
    };
    super::set_arglist_locked(true);
    let original_tab = live_state::current_tab();
    crate::upcalls_edit::reovim_upcall_l5i_nm_reset_visual_and_resel();
    visit_windows(&mut s);
    let count = if count > len || count <= 0 {
        len
    } else {
        count
    };
    editor_globals::add_autocmd_no_enter(1);
    editor_globals::add_autocmd_no_leave(1);
    let last_win = live_state::current_window().and_then(LiveWindow::id);
    let last_tab = live_state::current_tab();
    enter(lastwin_nofloating(None));
    open_windows(&mut s, count);
    retired::unlink(&s.args);
    super::set_arglist_locked(locked);
    editor_globals::add_autocmd_no_enter(-1);
    if last_tab.map(TabpageId::index) != s.new_tab.map(TabpageId::index) {
        go_to_listed_tab(last_tab);
        if let Some(window) = window_here(last_win) {
            enter(Some(window));
        }
    }
    go_to_listed_tab(s.new_tab);
    if let Some(tab) = original_tab.and_then(TabpageId::listed_in_place) {
        tabpage_store::set_last_used(Some(tab));
    }
    if let Some(window) = window_here(s.new_win) {
        enter(Some(window));
    }
    editor_globals::add_autocmd_no_leave(-1);
}

pub(crate) fn reovim_arglist_ex_all(e: &mut ExCommand<'_>) {
    if e.addr_count == 0 {
        e.set_line2(9999);
    }
    open_all(e.line2, e.forceit != 0, e.cmdidx == CMD_DROP);
}
