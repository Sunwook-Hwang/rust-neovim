//! :all visits existing tabs and windows before opening the missing argument files.
use super::{Host, current_list, entry, list_of, reovim_arglist_name, reovim_arglist_unlink};
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree},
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
use core::{ffi::c_void, mem::MaybeUninit, ptr};

#[repr(C)]
pub(super) struct AllCfg {
    pub(super) drop_command: i32,
    pub(super) command_error: unsafe extern "C" fn(bool),
}

#[repr(C)]
struct State {
    list: *mut super::ArgList,
    tab: i32,
    keep_tabs: bool,
    force: bool,
    use_firstwin: bool,
    opened: *mut u8,
    len: i32,
    new_win: *mut c_void,
    new_tab: *mut c_void,
}

unsafe fn starting_window() -> *mut c_void {
    unsafe {
        if load::<bool>(
            *crate::value::window::host::last_win(),
            crate::value::window::WIN_FLOATING,
        ) {
            *crate::value::window::host::last_win()
        } else {
            *crate::value::window::host::first_win()
        }
    }
}

unsafe fn next_window(win: *mut c_void) -> *mut c_void {
    unsafe {
        if load::<bool>(win, crate::value::window::WIN_FLOATING) {
            let prev = load(win, crate::value::window::WIN_PREV);
            if load::<bool>(prev, crate::value::window::WIN_FLOATING) {
                prev
            } else {
                *crate::value::window::host::first_win()
            }
        } else {
            let next = load::<*mut c_void>(win, crate::value::window::WIN_NEXT);
            if next.is_null() || load::<bool>(next, crate::value::window::WIN_FLOATING) {
                ptr::null_mut()
            } else {
                next
            }
        }
    }
}

unsafe fn mark_window(
    s: &mut State,
    win: *mut c_void,
    b: *mut c_void,
    weight: u8,
    h: &Host,
    _a: &AllCfg,
) -> i32 {
    unsafe {
        let name = load::<*mut u8>(b, crate::value::window::BUFFER_FULL_NAME);
        if name.is_null()
            || (!s.keep_tabs
                && (load::<i32>(b, crate::value::window::BUF_WINDOWS) > 1
                    || load::<i32>(win, crate::value::window::WIN_WIDTH)
                        != *crate::value::window::host::columns()
                    || (load::<bool>(win, crate::value::window::WIN_FLOATING)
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
            let slot = s.opened.add(i as usize);
            let mut index = i;
            if weight > *slot {
                *slot = weight;
                if i == 0 {
                    if !s.new_win.is_null() {
                        *field(s.new_win, crate::value::window::WIN_ARG_INDEX) = s.len;
                    }
                    s.new_win = win;
                    s.new_tab = *crate::value::window::host::current_tab();
                }
            } else if s.keep_tabs {
                index = s.len;
            }
            if list_of(win, h) != s.list {
                reovim_arglist_unlink(list_of(win, h), h);
                *field(win, crate::value::window::WIN_ALIST) = s.list;
                (*s.list).refs += 1;
            }
            return index;
        }
        s.len
    }
}

unsafe extern "C-unwind" fn reovim_arglist_close_unused(s: &mut State, a: &AllCfg) {
    unsafe {
        let h = super::retired::state_host();
        let original_win = *crate::value::window::host::current_win();
        let original_tab = *crate::value::window::host::current_tab();
        if s.tab > 0 {
            reovim_goto_tabpage_tp(*crate::value::window::host::first_tab(), true, true);
        }
        *crate::value::window::host::tab_move_disallowed().cast_mut() += 1;
        loop {
            let mut next_tab = load::<*mut c_void>(
                *crate::value::window::host::current_tab(),
                crate::value::window::TAB_NEXT,
            );
            let mut win = starting_window();
            while !win.is_null() {
                let mut next = next_window(win);
                let buf = load(win, crate::value::window::WIN_BUFFER);
                let weight = 1
                    + u8::from(*crate::value::window::host::current_tab() == original_tab)
                    + u8::from(
                        *crate::value::window::host::current_tab() == original_tab
                            && win == original_win,
                    );
                let index = mark_window(s, win, buf, weight, h, a);
                *field(win, crate::value::window::WIN_ARG_INDEX) = index;
                if index == s.len
                    && !s.keep_tabs
                    && (reovim_buf_hide(buf)
                        || s.force
                        || load::<i32>(buf, crate::value::window::BUF_WINDOWS) > 1
                        || !crate::value::window::eval_retired::reovim_window_buffer_changed(buf))
                {
                    if !reovim_buf_hide(buf)
                        && load::<i32>(buf, crate::value::window::BUF_WINDOWS) <= 1
                        && crate::value::window::eval_retired::reovim_window_buffer_changed(buf)
                    {
                        let mut reference = MaybeUninit::<Reference>::uninit();
                        reovim_buffer_reference(reference.as_mut_ptr(), buf);
                        reovim_cmd_autowrite(buf, false);
                        if !reovim_win_valid(win)
                            || !reovim_bufref_valid(reference.as_mut_ptr().cast())
                        {
                            win = starting_window();
                            continue;
                        }
                    }
                    if *crate::value::window::host::first_win()
                        == *crate::value::window::host::last_win()
                        && (load::<*mut c_void>(
                            *crate::value::window::host::first_tab(),
                            crate::value::window::TAB_NEXT,
                        )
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
        *crate::value::window::host::tab_move_disallowed().cast_mut() -= 1;
    }
}

unsafe fn move_open(s: &mut State, i: i32, a: &AllCfg) -> bool {
    unsafe {
        if load::<i32>(
            *crate::value::window::host::current_win(),
            crate::value::window::WIN_ARG_INDEX,
        ) == i
        {
            return true;
        }
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            if load::<i32>(win, crate::value::window::WIN_ARG_INDEX) == i {
                if s.keep_tabs {
                    s.new_win = win;
                    s.new_tab = *crate::value::window::host::current_tab();
                } else if !load::<bool>(win, crate::value::window::WIN_FLOATING) {
                    let parent = |win| {
                        load::<*mut c_void>(
                            load(win, crate::value::window::WIN_FRAME),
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
            win = load(win, crate::value::window::WIN_NEXT);
        }
        true
    }
}

unsafe extern "C-unwind" fn reovim_arglist_open_windows(s: &mut State, count: i32, a: &AllCfg) {
    unsafe {
        let h = super::retired::state_host();
        let buf = *crate::value::window::host::current_buf();
        let tab_drop_empty = s.keep_tabs
            && reovim_buffer_empty(buf)
            && load::<i32>(buf, crate::value::window::BUF_WINDOWS) == 1
            && load::<*mut u8>(buf, crate::value::window::BUFFER_FULL_NAME).is_null()
            && load::<i32>(buf, crate::value::window::BUFFER_CHANGED_FLAG) == 0;
        if tab_drop_empty {
            s.use_firstwin = true;
        }
        let mut split_ok = true;
        for i in 0..count {
            if h.interrupted.read_volatile() {
                break;
            }
            if s.list == h.global && i == (*h.global).entries.len - 1 {
                *h.had_last = true;
            }
            let mut stop = false;
            if *s.opened.add(i as usize) > 0 {
                stop = !move_open(s, i, a);
            } else if split_ok {
                if tab_drop_empty && i == count - 1 {
                    *crate::value::window::host::buffer_no_enter() -= 1;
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
                    *crate::value::window::host::buffer_no_leave() -= 1;
                }
                *field(
                    *crate::value::window::host::current_win(),
                    crate::value::window::WIN_ARG_INDEX,
                ) = i;
                if i == 0 {
                    s.new_win = *crate::value::window::host::current_win();
                    s.new_tab = *crate::value::window::host::current_tab();
                }
                let name = reovim_arglist_name(entry(s.list, i), h);
                let buf = load(
                    *crate::value::window::host::current_win(),
                    crate::value::window::WIN_BUFFER,
                );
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
                    *crate::value::window::host::buffer_no_enter() += 1;
                }
                if s.use_firstwin {
                    *crate::value::window::host::buffer_no_leave() += 1;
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

unsafe extern "C-unwind" fn reovim_arglist_open_all(count: i32, force: i32, keep: i32, a: &AllCfg) {
    unsafe {
        let h = super::retired::state_host();
        let locked = *h.locked;
        if *crate::value::window::host::cmdwin_type() != 0 {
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
            opened: reovim_xcalloc(len as usize, 1).cast(),
            len,
            new_win: ptr::null_mut(),
            new_tab: ptr::null_mut(),
        };
        s.list = current_list(h);
        (*s.list).refs += 1;
        *h.locked = true;
        let original_tab = *crate::value::window::host::current_tab();
        crate::upcalls_l5_input::reovim_upcall_l5i_nm_reset_visual_and_resel();
        reovim_arglist_close_unused(&mut s, a);
        let count = if count > len || count <= 0 {
            len
        } else {
            count
        };
        *crate::value::window::host::buffer_no_enter() += 1;
        *crate::value::window::host::buffer_no_leave() += 1;
        let last_win = *crate::value::window::host::current_win();
        let last_tab = *crate::value::window::host::current_tab();
        reovim_win_enter(reovim_lastwin_nofloating(ptr::null_mut()), false);
        reovim_arglist_open_windows(&mut s, count, a);
        reovim_arglist_unlink(s.list, h);
        *h.locked = locked;
        *crate::value::window::host::buffer_no_enter() -= 1;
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
        *crate::value::window::host::buffer_no_leave() -= 1;
        reovim_xfree(s.opened.cast());
    }
}

pub(super) unsafe fn reovim_arglist_ex_all(e: *mut Exarg, a: &AllCfg) {
    unsafe {
        if (*e).addr_count == 0 {
            (*e).line2 = 9999;
        }
        reovim_arglist_open_all(
            (*e).line2,
            (*e).forceit,
            i32::from((*e).cmdidx == a.drop_command),
            a,
        );
    }
}
