//! Exit, window-close, Ex-mode and file-find controllers borrow live Native state.
use super::{
    buffer_commands::{
        BufferReference, reovim_cmd_changed_any, reovim_cmd_check_changed,
        reovim_cmd_dialog_changed,
    },
    display::reovim_not_exiting,
    filename::reovim_findfunc_file,
    lifecycle::{reovim_cmd_before_quit, reovim_cmd_before_quit_all, reovim_cmd_check_more},
    navigation::{reovim_ex_back_window, reovim_ex_prepare_preview},
    operations::cursor,
    ranges::{Exarg, read},
};
use crate::command::ex_docmd_retired::{editing_native, normal_native};
use crate::{
    allocation::reovim_xfree,
    event::lifecycle::leave::getout,
    garray::string_len,
    message::emsg,
    value::{
        marks::direct::setpcmark,
        window::{control::only_one_window, frame::direct::win_close},
    },
};
use core::{ffi::c_void, mem, ptr};
fn editing_error_text(kind: i32) -> *const u8 {
    match kind {
        0 => c"Entering Ex mode.  Type \"visual\" to go to Normal mode."
            .as_ptr()
            .cast(),
        1 => c"E749: Empty buffer".as_ptr().cast(),
        2 => c"E501: At end-of-file".as_ptr().cast(),
        _ => c"E813: Cannot close autocmd window".as_ptr().cast(),
    }
}
fn id(i: usize) -> i32 {
    editing_native::id(i)
}
unsafe fn field<T>(p: *mut c_void, i: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(editing_native::offset(i)).cast() }
}
/// # Safety
/// Exit callbacks preserve Native nonreturning behavior and autocommands may change current state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_exit(e: *mut Exarg) {
    unsafe {
        let l = &*normal_native::lifecycle();
        let nav = &*l.navigation();
        let b = &*l.buffers();
        let r = &*normal_native::range();
        let display = &*editing_native::display();
        if *nav.command_window_type() != 0 {
            *nav.command_window_result() = id(0);
            return;
        }
        if crate::command::ex_docmd_retired::text_locked() {
            super::ex_docmd_retired::text_locked_msg();
            return;
        }
        let saved = *b.exiting();
        if reovim_cmd_check_more(false, (*e).forceit != 0, l) == 1 && only_one_window() {
            *b.exiting() = true;
        }
        if (((*e).cmdidx == id(1) || super::ex_cmds_retired::bufIsChanged(*r.buffer()))
            && super::ex_docmd_retired::do_write(e) == 0)
            || reovim_cmd_before_quit(*r.window(), false, (*e).forceit != 0, l)
            || reovim_cmd_check_more(true, (*e).forceit != 0, l) == 0
            || (only_one_window() && reovim_cmd_changed_any((*e).forceit != 0, false, b))
        {
            reovim_not_exiting(saved, display);
        } else {
            if only_one_window() {
                getout(0);
            }
            reovim_not_exiting(saved, display);
            win_close(
                *r.window(),
                !super::ex_cmds_retired::buf_hide(*field(*r.window(), 0)),
                (*e).forceit != 0,
            );
        }
    }
}
/// # Safety
/// The selected window follows Native lifetime rules across QuitPre; no borrowed Rust references cross the callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_quit(e: *mut Exarg) {
    unsafe {
        let l = &*normal_native::lifecycle();
        let nav = &*l.navigation();
        let b = &*l.buffers();
        let r = &*normal_native::range();
        if *nav.command_window_type() != 0 {
            *nav.command_window_result() = id(0);
            return;
        }
        if crate::command::ex_docmd_retired::text_locked() {
            super::ex_docmd_retired::text_locked_msg();
            return;
        }
        let mut win = *r.window();
        if (*e).addr_count > 0 {
            win = *r.first_window();
            let mut nr = (*e).line2;
            while !read::<*mut c_void>(win, 5, r).is_null() {
                nr -= 1;
                if nr <= 0 {
                    break;
                }
                win = read(win, 5, r);
            }
        }
        if crate::command::ex_docmd_retired::curbuf_locked()
            || reovim_cmd_before_quit(win, false, (*e).forceit != 0, l)
        {
            return;
        }
        let saved = *b.exiting();
        if reovim_cmd_check_more(false, (*e).forceit != 0, l) == 1 && only_one_window() {
            *b.exiting() = true;
        }
        let buffer = *field(win, 0);
        let flags = if *b.autowrite_all() != 0 { id(2) } else { 0 }
            | if (*e).forceit != 0 { id(3) } else { 0 }
            | id(4);
        if (!super::ex_cmds_retired::buf_hide(buffer) && reovim_cmd_check_changed(buffer, flags, b))
            || reovim_cmd_check_more(true, (*e).forceit != 0, l) == 0
            || (only_one_window() && reovim_cmd_changed_any((*e).forceit != 0, true, b))
        {
            reovim_not_exiting(saved, editing_native::display());
        } else {
            if only_one_window()
                && (*r.first_window() == *nav.last_window() || (*e).addr_count == 0)
            {
                getout(0);
            }
            reovim_not_exiting(saved, editing_native::display());
            win_close(
                win,
                !super::ex_cmds_retired::buf_hide(*field(win, 0)) || (*e).forceit != 0,
                (*e).forceit != 0,
            );
        }
    }
}
/// # Safety
/// Host state follows the quit-all controller's save/restore contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_quitall(e: *mut Exarg) {
    unsafe {
        let l = &*normal_native::lifecycle();
        let b = &*l.buffers();
        if reovim_cmd_before_quit_all(e, l) == 0 {
            return;
        }
        let saved = *b.exiting();
        *b.exiting() = true;
        if (*e).forceit != 0 || !reovim_cmd_changed_any(false, false, b) {
            getout(0);
        }
        reovim_not_exiting(saved, editing_native::display());
    }
}
/// # Safety
/// Window and optional tab remain live; changed-buffer dialogs may invalidate the buffer reference.
pub unsafe extern "C-unwind" fn reovim_ex_window_close(
    force: i32,
    win: *mut c_void,
    tab: *mut c_void,
) {
    unsafe {
        let l = &*normal_native::lifecycle();
        let b = &*l.buffers();
        let _nav = &*l.navigation();
        if super::ex_docmd_retired::is_aucmd_win(win) {
            emsg(editing_error_text(3));
            return;
        }
        if !*field::<bool>(win, 1) && crate::command::ex_docmd_retired::window_layout_locked(id(5))
        {
            return;
        }
        let buffer = *field(win, 0);
        let mut hide =
            super::ex_cmds_retired::bufIsChanged(buffer) && *field::<i32>(buffer, 2) <= 1;
        if hide && !super::ex_cmds_retired::buf_hide(buffer) && force == 0 {
            if (*b.confirm() != 0 || *b.modifier_flags() & id(6) != 0) && *b.write() != 0 {
                let mut reference = mem::MaybeUninit::<BufferReference>::uninit();
                super::ex_cmds_retired::set_bufref(reference.as_mut_ptr(), buffer);
                reovim_cmd_dialog_changed(buffer, false, b);
                if super::ex_cmds_retired::bufref_valid(reference.as_mut_ptr())
                    && super::ex_cmds_retired::bufIsChanged(buffer)
                {
                    return;
                }
                hide = false;
            } else {
                super::ex_cmds_retired::no_write_message();
                return;
            }
        }
        let free = !hide && !super::ex_cmds_retired::buf_hide(buffer);
        if tab.is_null() {
            win_close(win, free, force != 0);
        } else {
            super::ex_docmd_retired::win_close_othertab(win, i32::from(free), tab, force != 0);
        }
    }
}
/// # Safety
/// Ex-mode command callbacks may replace buffers/windows; each cursor/tick query reads current Native state.
pub unsafe extern "C-unwind" fn reovim_do_exmode() {
    unsafe {
        let r = &*normal_native::range();
        let l = &*normal_native::lifecycle();
        let b = &*l.buffers();
        let display = &*editing_native::display();
        let nav = &*l.navigation();
        *editing_native::exmode() = true;
        *normal_native::state() = id(7);
        super::ex_docmd_retired::may_trigger_modechanged();
        // Global execution resumes at its caller after switching to Ex mode.
        if *editing_native::global_busy() != 0 {
            return;
        }
        let saved = *normal_native::scroll();
        *display.disabled() += 1;
        *b.no_wait() += 1; // message dispatch uses the Native text, without error severity.
        super::ex_docmd_retired::msg(editing_error_text(0), 0);
        while *editing_native::exmode() {
            if *normal_native::normal_busy() > 0 && (*normal_native::type_buffer()).length == 0 {
                *editing_native::exmode() = false;
                break;
            }
            *normal_native::scroll() = 1;
            *display.wait_return() = false;
            *editing_native::pressed_return() = false;
            *editing_native::no_reprint() = false;
            let tick = super::ex_docmd_retired::reovim_editing_changedtick(*r.buffer());
            let row = *editing_native::message_row();
            let line = (*cursor(&*normal_native::operations())).line;
            *editing_native::command_row() = *editing_native::message_row();
            (*normal_native::services()).command(
                ptr::null_mut(),
                editing_native::ex_getter(),
                ptr::null_mut(),
                0,
            );
            *editing_native::lines_left() = *nav.rows() - 1;
            if (line != (*cursor(&*normal_native::operations())).line
                || tick != super::ex_docmd_retired::reovim_editing_changedtick(*r.buffer()))
                && !*editing_native::no_reprint()
            {
                if *field::<i32>(*r.buffer(), 3) & id(8) != 0 {
                    emsg(editing_error_text(1));
                } else {
                    if *editing_native::pressed_return() {
                        super::ex_docmd_retired::msg_scroll_flush();
                        *editing_native::message_row() = row;
                        if row == *nav.rows() - 1 {
                            *editing_native::message_row() -= 1;
                        }
                    }
                    *b.message_col() = 0;
                    super::ex_docmd_retired::print_line_no_prefix(
                        (*cursor(&*normal_native::operations())).line,
                        false,
                        false,
                    );
                    super::ex_docmd_retired::msg_clr_eos();
                }
            } else if *editing_native::pressed_return() && !*editing_native::no_reprint() {
                emsg(editing_error_text(
                    if *field::<i32>(*r.buffer(), 3) & id(8) != 0 {
                        1
                    } else {
                        2
                    },
                ));
            }
        }
        *display.disabled() -= 1;
        *b.no_wait() -= 1;
        crate::screen::reovim_redraw_all_later(id(9), crate::host_tables::screen());
        crate::screen::update_screen();
        *display.wait_return() = false;
        *normal_native::scroll() = saved;
    }
}
/// # Safety
/// Finder allocations and the transient argument retain Native ownership through the edit callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_find(e: *mut Exarg) {
    unsafe {
        let r = &*normal_native::range();
        let alloc = (*(*r.lookup()).arguments()).allocation();
        if !editing_native::can_set_buffer((*e).forceit) {
            return;
        }
        let name = if *super::ex_docmd_retired::get_findfunc() != 0 {
            reovim_findfunc_file(
                (*e).arg,
                string_len((*e).arg),
                if (*e).addr_count > 0 { (*e).line2 } else { 1 },
            )
        } else {
            let mut file = ptr::null_mut();
            let mut search = ptr::null_mut();
            let mut name = super::ex_docmd_retired::find_file_in_path(
                (*e).arg,
                string_len((*e).arg),
                id(10),
                1,
                *field(*r.buffer(), 4),
                &mut file,
                &mut search,
            );
            if (*e).addr_count > 0 {
                let mut count = (*e).line2;
                while !name.is_null() {
                    count -= 1;
                    if count <= 0 {
                        break;
                    }
                    reovim_xfree(name.cast(), alloc);
                    name = super::ex_docmd_retired::find_file_in_path(
                        ptr::null_mut(),
                        0,
                        id(10),
                        0,
                        *field(*r.buffer(), 4),
                        &mut file,
                        &mut search,
                    );
                }
            }
            reovim_xfree(file.cast(), alloc);
            super::ex_docmd_retired::vim_findfile_cleanup(search);
            name
        };
        if name.is_null() {
            return;
        }
        (*e).arg = name;
        reovim_do_exedit(e, ptr::null_mut());
        reovim_xfree(name.cast(), alloc);
    }
}
/// # Safety
/// Native preview helpers and editor preserve the saved window identity.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_preview_edit(e: *mut Exarg) {
    unsafe {
        let nav = (*normal_native::lifecycle()).navigation();
        let win = *(*normal_native::range()).window();
        reovim_ex_prepare_preview(nav);
        reovim_do_exedit(e, ptr::null_mut());
        reovim_ex_back_window(win, nav);
    }
}

/// # Safety
/// Editing/autocommand callbacks may replace current state; cleanup state is initialized by the matching Native callback before use.
pub unsafe extern "C-unwind" fn reovim_do_exedit(e: *mut Exarg, old: *mut c_void) {
    unsafe {
        let r = &*normal_native::range();
        let l = &*normal_native::lifecycle();
        let b = &*l.buffers();
        let _nav = &*l.navigation();
        let display = &*editing_native::display();
        if *editing_native::exmode() && matches_command((*e).cmdidx, &[11, 12]) {
            *editing_native::exmode() = false;
            *editing_native::pressed_return() = false;
            if super::ex_docmd_retired::reovim_editing_cmdline_ui() {
                editing_native::leave_cmdline();
            }
            if *(*e).arg == 0 {
                if *editing_native::global_busy() != 0 {
                    if !(*e).nextcmd.is_null() {
                        super::ex_docmd_retired::stuffReadbuff((*e).nextcmd);
                        (*e).nextcmd = ptr::null_mut();
                    }
                    let disabled = *display.disabled();
                    *display.disabled() = 0;
                    let wait = *b.no_wait();
                    *b.no_wait() = 0;
                    *display.wait_return() = false;
                    let scroll = *normal_native::scroll();
                    *normal_native::scroll() = 0;
                    crate::screen::reovim_redraw_all_later(id(9), crate::host_tables::screen());
                    *editing_native::pending_exmode() = true;
                    super::ex_docmd_retired::normal_enter(false, true);
                    *editing_native::pending_exmode() = false;
                    *display.disabled() = disabled;
                    *b.no_wait() = wait;
                    *normal_native::scroll() = scroll;
                }
                return;
            }
        }
        if matches_command((*e).cmdidx, &[13, 14, 15, 16]) && *(*e).arg == 0 {
            setpcmark();
            super::ex_docmd_retired::do_ecmd(
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                e,
                id(17),
                id(18) + if (*e).forceit != 0 { id(19) } else { 0 },
                if old.is_null() {
                    *r.window()
                } else {
                    ptr::null_mut()
                },
            );
        } else if !matches_command((*e).cmdidx, &[20, 21]) || *(*e).arg != 0 {
            if *(*e).arg != 0 && super::ex_docmd_retired::text_or_buf_locked() {
                return;
            }
            let readonly = *editing_native::readonly();
            if matches_command((*e).cmdidx, &[12, 22]) {
                *editing_native::readonly() = true;
            } else if (*e).cmdidx == id(23) {
                *editing_native::readonly() = false;
            }
            if !matches_command((*e).cmdidx, &[24, 25]) {
                setpcmark();
            }
            let flags = if super::ex_cmds_retired::buf_hide(*r.buffer()) {
                id(18)
            } else {
                0
            } + if (*e).forceit != 0 { id(19) } else { 0 }
                + if !old.is_null() { id(26) } else { 0 }
                + if (*e).cmdidx == id(25) { id(27) } else { 0 }
                + if (*e).cmdidx == id(24) { id(28) } else { 0 };
            if super::ex_docmd_retired::do_ecmd(
                0,
                if (*e).cmdidx == id(23) {
                    ptr::null_mut()
                } else {
                    (*e).arg
                },
                ptr::null_mut(),
                e,
                (*e).do_ecmd_lnum,
                flags,
                if old.is_null() {
                    *r.window()
                } else {
                    ptr::null_mut()
                },
            ) == 0
            {
                if !old.is_null() {
                    let hide = super::ex_cmds_retired::bufIsChanged(*r.buffer())
                        && *field::<i32>(*r.buffer(), 2) <= 1;
                    if !hide || super::ex_cmds_retired::buf_hide(*r.buffer()) {
                        let mut cleanup =
                            mem::MaybeUninit::<crate::ex_eval::cleanup::Cleanup>::uninit();
                        super::ex_docmd_retired::enter_cleanup(cleanup.as_mut_ptr());
                        win_close(
                            *r.window(),
                            !hide && !super::ex_cmds_retired::buf_hide(*r.buffer()),
                            false,
                        );
                        super::ex_docmd_retired::leave_cleanup(cleanup.as_mut_ptr());
                    }
                }
            } else if *editing_native::readonly() && *field::<i32>(*r.buffer(), 2) == 1 {
                *field::<i32>(*r.buffer(), 5) = 1;
            }
            *editing_native::readonly() = readonly;
        } else {
            if !(*e).do_ecmd_cmd.is_null() {
                crate::command::ex_docmd_retired::do_cmdline_cmd((*e).do_ecmd_cmd);
            }
            let invalid = *field::<i32>(*r.window(), 6);
            super::ex_docmd_retired::check_arg_idx(*r.window());
            if invalid != *field::<i32>(*r.window(), 6) {
                crate::command::ex_docmd_retired::maketitle();
            }
        }
        if !old.is_null()
            && *(*e).arg != 0
            && *r.window() != old
            && crate::command::ex_docmd_retired::win_valid(old)
            && *field::<*mut c_void>(old, 0) != *r.buffer()
            && *b.modifier_flags() & id(29) == 0
        {
            *field::<i32>(old, 7) = read(*r.buffer(), 3, r);
        }
        *editing_native::no_reprint() = true;
    }
}
fn matches_command(command: i32, indices: &[usize]) -> bool {
    indices.iter().any(|i| command == id(*i))
}
/// # Safety
/// Tab/window creation may trigger autocommands; alternate-buffer updates use live current state and validate the saved window.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_splitview(e: *mut Exarg) {
    unsafe {
        let r = &*normal_native::range();
        let l = &*normal_native::lifecycle();
        let b = &*l.buffers();
        let _nav = &*l.navigation();
        let alloc = (*(*r.lookup()).arguments()).allocation();
        let old = *r.window();
        let mut name = ptr::null_mut();
        let tab = matches_command((*e).cmdidx, &[15, 30, 14]);
        if crate::storage::buffer::bt_quickfix(*r.buffer()) && *b.modifier_tab() == 0 {
            if (*e).cmdidx == id(20) {
                (*e).cmdidx = id(13);
            }
            if (*e).cmdidx == id(21) {
                (*e).cmdidx = id(16);
            }
        }
        'split: {
            if matches_command((*e).cmdidx, &[31, 30]) {
                if *super::ex_docmd_retired::get_findfunc() != 0 {
                    name = reovim_findfunc_file(
                        (*e).arg,
                        string_len((*e).arg),
                        if (*e).addr_count > 0 { (*e).line2 } else { 1 },
                    );
                } else {
                    let mut file = ptr::null_mut();
                    let mut search = ptr::null_mut();
                    name = super::ex_docmd_retired::find_file_in_path(
                        (*e).arg,
                        string_len((*e).arg),
                        id(10),
                        1,
                        *field(*r.buffer(), 4),
                        &mut file,
                        &mut search,
                    );
                    reovim_xfree(file.cast(), alloc);
                    super::ex_docmd_retired::vim_findfile_cleanup(search);
                }
                if name.is_null() {
                    break 'split;
                }
                (*e).arg = name;
            }
            if tab {
                let after = if *b.modifier_tab() != 0 {
                    *b.modifier_tab()
                } else if (*e).addr_count == 0 {
                    0
                } else {
                    (*e).line2 + 1
                };
                if !super::ex_docmd_retired::win_new_tabpage(after, (*e).arg, true, ptr::null_mut())
                    .is_null()
                {
                    reovim_do_exedit(e, old);
                    crate::autocmd::apply_autocmds(
                        id(32),
                        ptr::null(),
                        ptr::null(),
                        false,
                        *r.buffer(),
                    );
                    if *r.window() != old
                        && crate::command::ex_docmd_retired::win_valid(old)
                        && *field::<*mut c_void>(old, 0) != *r.buffer()
                        && *b.modifier_flags() & id(29) == 0
                    {
                        *field::<i32>(old, 7) = read(*r.buffer(), 3, r);
                    }
                }
            } else if editing_native::split(
                if (*e).addr_count > 0 { (*e).line2 } else { 0 },
                if *(*e).cmd == b'v' { id(33) } else { 0 },
            ) != 0
            {
                if *(*e).arg != 0 {
                    *field::<i32>(*r.window(), 8) = 0;
                    *field::<i32>(*r.window(), 9) = 0;
                } else {
                    super::ex_docmd_retired::do_check_scrollbind(false);
                }
                reovim_do_exedit(e, old);
            }
        }
        reovim_xfree(name.cast(), alloc);
    }
}
