//! :all visits existing tabs and windows before opening the missing argument files.
use super::{Host, current_list, retired};
use crate::{
    autocmd::context::reovim_autocmd_is_window,
    command::{buffer_commands::reovim_cmd_autowrite, file_edit::reovim_do_ecmd, ranges::Exarg},
    options::{field, load},
    storage::buffer::{Reference, reovim_buffer_empty, reovim_buffer_reference},
    value::window::{
        control::{reovim_win_enter, reovim_win_valid},
        reovim_buf_hide, reovim_bufref_valid, reovim_goto_tabpage_tp, reovim_lastwin_nofloating,
        reovim_tabpage_index, reovim_valid_tabpage, reovim_win_close, reovim_win_move_after,
        reovim_win_split,
    },
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub(super) struct AllCfg {
    pub(super) drop_command: i32,
    pub(super) command_error: fn(bool),
}

struct State {
    list: *mut super::ArgList,
    tab: i32,
    keep_tabs: bool,
    force: bool,
    use_firstwin: bool,
    opened: Vec<u8>,
    len: i32,
    new_win: *mut c_void,
    new_tab: *mut c_void,
}

fn starting_window() -> *mut c_void {
    // SAFETY: Main-thread window list globals are initialized.
    unsafe {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::last_win(),
        )
        .read(reovim_state::typed_refs::win::FLOATING)
        {
            *crate::value::window::host::last_win()
        } else {
            *crate::value::window::host::first_win()
        }
    }
}

fn next_window(win: *mut c_void) -> *mut c_void {
    // SAFETY: `win` is a live `win_T*` on the editor main thread.
    unsafe {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FLOATING)
        {
            let prev = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::PREV)
                .cast();
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(prev)
                .read(reovim_state::typed_refs::win::FLOATING)
            {
                prev
            } else {
                *crate::value::window::host::first_win()
            }
        } else {
            let next = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT);
            if next.is_null()
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(next)
                    .read(reovim_state::typed_refs::win::FLOATING)
            {
                ptr::null_mut()
            } else {
                next
            }
        }
    }
}

fn mark_window(
    s: &mut State,
    win: *mut c_void,
    b: *mut c_void,
    weight: u8,
    h: &Host,
    _a: &AllCfg,
) -> i32 {
    // SAFETY: `win` and `b` are live main-thread `win_T*`/`buf_T*` pointers.
    unsafe {
        let name = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::FULL_NAME);
        if name.is_null()
            || (!s.keep_tabs
                && (reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                    .read(reovim_state::typed_refs::buf::WINDOWS)
                    > 1
                    || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::WIDTH)
                        != *crate::value::window::host::columns()
                    || (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::FLOATING)
                        && !reovim_autocmd_is_window(win))))
        {
            return s.len;
        }
        for i in 0..s.len {
            if i >= (*s.list).entries.len {
                continue;
            }
            if !super::index::matches_buffer(s.list, i, b, h) {
                continue;
            }
            let slot = &mut s.opened[i as usize];
            let mut index = i;
            if weight > *slot {
                *slot = weight;
                if i == 0 {
                    if !s.new_win.is_null() {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(s.new_win)
                            .field(reovim_state::typed_refs::win::ARG_INDEX) = s.len;
                    }
                    s.new_win = win;
                    s.new_tab = *crate::value::window::host::current_tab();
                }
            } else if s.keep_tabs {
                index = s.len;
            }
            let win_list: *mut super::ArgList =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::ALIST)
                    .cast();
            if win_list != s.list {
                retired::alist_unlink(win_list);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::ALIST)
                    .cast() = s.list;
                (*s.list).refs += 1;
            }
            return index;
        }
        s.len
    }
}

fn reovim_arglist_close_unused(s: &mut State, a: &AllCfg) {
    // SAFETY: Main-thread tab/window/buffer lists are initialized.
    unsafe {
        let h = super::retired::state_host();
        let original_win = *crate::value::window::host::current_win();
        let original_tab = *crate::value::window::host::current_tab();
        if s.tab > 0 {
            reovim_goto_tabpage_tp(*crate::value::window::host::first_tab(), true, true);
        }
        reovim_base::editor_globals::set_tabpage_move_disallowed(
            reovim_base::editor_globals::tabpage_move_disallowed() + 1,
        );
        loop {
            let mut next_tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
                *crate::value::window::host::current_tab(),
            )
            .read(reovim_state::typed_refs::tab::NEXT);
            let mut win = starting_window();
            while !win.is_null() {
                let mut next = next_window(win);
                let buf = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast();
                let weight = 1
                    + u8::from(*crate::value::window::host::current_tab() == original_tab)
                    + u8::from(
                        *crate::value::window::host::current_tab() == original_tab
                            && win == original_win,
                    );
                let index = mark_window(s, win, buf, weight, h, a);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::ARG_INDEX) = index;
                if index == s.len
                    && !s.keep_tabs
                    && (reovim_buf_hide(buf)
                        || s.force
                        || reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                            .read(reovim_state::typed_refs::buf::WINDOWS)
                            > 1
                        || !crate::value::window::eval_retired::reovim_window_buffer_changed(buf))
                {
                    if !reovim_buf_hide(buf)
                        && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                            .read(reovim_state::typed_refs::buf::WINDOWS)
                            <= 1
                        && crate::value::window::eval_retired::reovim_window_buffer_changed(buf)
                    {
                        let mut reference = Reference {
                            buffer: ptr::null_mut(),
                            number: 0,
                            free_count: 0,
                        };
                        reovim_buffer_reference(&raw mut reference, buf);
                        reovim_cmd_autowrite(buf, false);
                        if !reovim_win_valid(win)
                            || !reovim_bufref_valid((&raw mut reference).cast())
                        {
                            win = starting_window();
                            continue;
                        }
                    }
                    if *crate::value::window::host::first_win()
                        == *crate::value::window::host::last_win()
                        && (reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
                            *crate::value::window::host::first_tab(),
                        )
                        .read(reovim_state::typed_refs::tab::NEXT)
                        .is_null()
                            || s.tab == 0)
                    {
                        s.use_firstwin = true;
                    } else {
                        reovim_win_close(
                            win,
                            !reovim_buf_hide(buf) && !crate::value::window::eval_retired::reovim_window_buffer_changed(buf),
                            false,
                        );
                        if !reovim_win_valid(next) {
                            next = starting_window();
                        }
                    }
                }
                win = next;
            }
            if s.tab == 0 || next_tab.is_null() {
                break;
            }
            if !reovim_valid_tabpage(next_tab) {
                next_tab = *crate::value::window::host::first_tab();
            }
            reovim_goto_tabpage_tp(next_tab, true, true);
        }
        reovim_base::editor_globals::set_tabpage_move_disallowed(
            reovim_base::editor_globals::tabpage_move_disallowed() - 1,
        );
    }
}

fn move_open(s: &mut State, i: i32, a: &AllCfg) -> bool {
    // SAFETY: Main-thread window list is initialized.
    unsafe {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .read(reovim_state::typed_refs::win::ARG_INDEX)
            == i
        {
            return true;
        }
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::ARG_INDEX)
                == i
            {
                if s.keep_tabs {
                    s.new_win = win;
                    s.new_tab = *crate::value::window::host::current_tab();
                } else if !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::FLOATING)
                {
                    let parent = |win| {
                        load::<*mut c_void>(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                .read(reovim_state::typed_refs::win::FRAME)
                                .cast(),
                            crate::value::window::FRAME_PARENT,
                        )
                    };
                    if parent(win) != parent(*crate::value::window::host::current_win()) {
                        (a.command_error)(false);
                        return false;
                    }
                    reovim_win_move_after(win, *crate::value::window::host::current_win());
                }
                break;
            }
            win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        true
    }
}

fn reovim_arglist_open_windows(s: &mut State, count: i32, a: &AllCfg) {
    // SAFETY: Main-thread buffer/window/arglist state is initialized.
    unsafe {
        let h = super::retired::state_host();
        let buf = *crate::value::window::host::current_buf();
        let tab_drop_empty = s.keep_tabs
            && reovim_buffer_empty(buf)
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                .read(reovim_state::typed_refs::buf::WINDOWS)
                == 1
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                .read(reovim_state::typed_refs::buf::FULL_NAME)
                .is_null()
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                .read(reovim_state::typed_refs::buf::CHANGED)
                == 0;
        if tab_drop_empty {
            s.use_firstwin = true;
        }
        let mut split_ok = true;
        for i in 0..count {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            if s.list == h.global && i == (*h.global).entries.len - 1 {
                reovim_base::editor_globals::set_arg_had_last(true);
            }
            let mut stop = false;
            if s.opened[i as usize] > 0 {
                stop = !move_open(s, i, a);
            } else if split_ok {
                if tab_drop_empty && i == count - 1 {
                    reovim_base::editor_globals::add_autocmd_no_enter(-1);
                }
                if !s.use_firstwin {
                    let equal = *crate::value::window::host::equal_always() != 0;
                    *crate::value::window::host::equal_always().cast_mut() = 1;
                    split_ok = reovim_win_split(0, 0x41) != 0;
                    *crate::value::window::host::equal_always().cast_mut() = i32::from(equal);
                    if !split_ok {
                        continue;
                    }
                } else {
                    reovim_base::editor_globals::add_autocmd_no_leave(-1);
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::ARG_INDEX) = i;
                if i == 0 {
                    s.new_win = *crate::value::window::host::current_win();
                    s.new_tab = *crate::value::window::host::current_tab();
                }
                let name = super::entry_name(&(*s.list).entries()[i as usize]);
                let buf = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::BUFFER)
                .cast();
                let hide = reovim_buf_hide(buf)
                    || crate::value::window::eval_retired::reovim_window_buffer_changed(buf);
                reovim_do_ecmd(
                    0,
                    name,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    1,
                    4 | i32::from(hide),
                    *crate::value::window::host::current_win(),
                );
                if tab_drop_empty && i == count - 1 {
                    reovim_base::editor_globals::add_autocmd_no_enter(1);
                }
                if s.use_firstwin {
                    reovim_base::editor_globals::add_autocmd_no_leave(1);
                }
                s.use_firstwin = false;
            }
            crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
            if s.tab > 0
                && i64::from(reovim_tabpage_index(ptr::null_mut()))
                    <= *crate::value::window::host::tab_max()
            {
                *crate::value::window::host::tab_modifier() = 9999;
            }
            if stop {
                break;
            }
        }
    }
}

fn reovim_arglist_open_all(count: i32, force: i32, keep: i32, a: &AllCfg) {
    // SAFETY: Main-thread arglist/window/tab globals are initialized.
    unsafe {
        let h = super::retired::state_host();
        let locked = super::arglist_locked();
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            (a.command_error)(true);
            return;
        }
        if (*current_list(h)).entries.len <= 0 {
            return;
        }
        crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        let len = (*current_list(h)).entries.len;
        let mut s = State {
            list: ptr::null_mut(),
            tab: *crate::value::window::host::tab_modifier(),
            keep_tabs: keep != 0,
            force: force != 0,
            use_firstwin: false,
            opened: vec![0u8; len as usize],
            len,
            new_win: ptr::null_mut(),
            new_tab: ptr::null_mut(),
        };
        s.list = current_list(h);
        (*s.list).refs += 1;
        super::set_arglist_locked(true);
        let original_tab = *crate::value::window::host::current_tab();
        crate::upcalls_l5_input::reovim_upcall_l5i_nm_reset_visual_and_resel();
        reovim_arglist_close_unused(&mut s, a);
        let count = if count > len || count <= 0 {
            len
        } else {
            count
        };
        reovim_base::editor_globals::add_autocmd_no_enter(1);
        reovim_base::editor_globals::add_autocmd_no_leave(1);
        let last_win = *crate::value::window::host::current_win();
        let last_tab = *crate::value::window::host::current_tab();
        reovim_win_enter(reovim_lastwin_nofloating(ptr::null_mut()), false);
        reovim_arglist_open_windows(&mut s, count, a);
        retired::alist_unlink(s.list);
        super::set_arglist_locked(locked);
        reovim_base::editor_globals::add_autocmd_no_enter(-1);
        if last_tab != s.new_tab {
            if reovim_valid_tabpage(last_tab) {
                reovim_goto_tabpage_tp(last_tab, true, true);
            }
            if reovim_win_valid(last_win) {
                reovim_win_enter(last_win, false);
            }
        }
        if reovim_valid_tabpage(s.new_tab) {
            reovim_goto_tabpage_tp(s.new_tab, true, true);
        }
        if reovim_valid_tabpage(original_tab) {
            *crate::value::window::host::lastused_tab() = original_tab;
        }
        if reovim_win_valid(s.new_win) {
            reovim_win_enter(s.new_win, false);
        }
        reovim_base::editor_globals::add_autocmd_no_leave(-1);
    }
}

pub(super) fn reovim_arglist_ex_all(e: *mut Exarg, a: &AllCfg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:all`/`:drop`.
    let (line2, forceit, keep) = unsafe {
        let e = &mut *e;
        if e.addr_count == 0 {
            e.line2 = 9999;
        }
        (e.line2, e.forceit, i32::from(e.cmdidx == a.drop_command))
    };
    reovim_arglist_open_all(line2, forceit, keep, a);
}
