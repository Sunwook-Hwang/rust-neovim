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
    ranges::Exarg,
};
use crate::command::ex_docmd_retired::{editing_native, normal_native};
use crate::{
    allocation::reovim_xfree,
    event::lifecycle::leave::getout,
    garray::string_len,
    message::emsg,
    value::window::{control::only_one_window, frame::direct::win_close},
};
use core::{ffi::c_void, mem, ptr};
use reovim_features::ex_command::ExCommand;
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
pub(crate) fn reovim_ex_exit(e: &mut ExCommand<'_>) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(id(0));
            return;
        }
        if crate::command::ex_docmd_retired::text_locked() {
            super::ex_docmd_retired::text_locked_msg();
            return;
        }
        let saved = reovim_base::editor_globals::exiting();
        if reovim_cmd_check_more(false, e.forceit != 0) == 1 && only_one_window() {
            reovim_base::editor_globals::set_exiting(true);
        }
        if ((e.cmdidx == id(1) || super::ex_cmds_retired::bufIsChanged(*super::ranges::buffer()))
            && super::ex_docmd_retired::do_write(e.as_mut_ptr()) == 0)
            || reovim_cmd_before_quit(*super::ranges::window(), false, e.forceit != 0)
            || reovim_cmd_check_more(true, e.forceit != 0) == 0
            || (only_one_window() && reovim_cmd_changed_any(e.forceit != 0, false))
        {
            reovim_not_exiting(saved);
        } else {
            if only_one_window() {
                getout(0);
            }
            reovim_not_exiting(saved);
            win_close(
                *super::ranges::window(),
                !super::ex_cmds_retired::buf_hide(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *super::ranges::window(),
                    )
                    .read(reovim_state::typed_refs::win::BUFFER),
                ),
                e.forceit != 0,
            );
        }
    }
}
pub(crate) fn reovim_ex_quit(e: &mut ExCommand<'_>) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if reovim_base::editor_globals::cmdwin_type() != 0 {
            reovim_base::editor_globals::set_cmdwin_result(id(0));
            return;
        }
        if crate::command::ex_docmd_retired::text_locked() {
            super::ex_docmd_retired::text_locked_msg();
            return;
        }
        let mut win = *super::ranges::window();
        if e.addr_count > 0 {
            win = *super::ranges::first_window();
            let mut nr = e.line2;
            while !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .is_null()
            {
                nr -= 1;
                if nr <= 0 {
                    break;
                }
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NEXT);
            }
        }
        if crate::command::ex_docmd_retired::curbuf_locked()
            || reovim_cmd_before_quit(win, false, e.forceit != 0)
        {
            return;
        }
        let saved = reovim_base::editor_globals::exiting();
        if reovim_cmd_check_more(false, e.forceit != 0) == 1 && only_one_window() {
            reovim_base::editor_globals::set_exiting(true);
        }
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER);
        let flags = if *super::buffer_commands::autowrite_all() != 0 {
            id(2)
        } else {
            0
        } | if e.forceit != 0 { id(3) } else { 0 }
            | id(4);
        if (!super::ex_cmds_retired::buf_hide(buffer) && reovim_cmd_check_changed(buffer, flags))
            || reovim_cmd_check_more(true, e.forceit != 0) == 0
            || (only_one_window() && reovim_cmd_changed_any(e.forceit != 0, true))
        {
            reovim_not_exiting(saved);
        } else {
            if only_one_window()
                && (*super::ranges::first_window() == *super::navigation::last_window()
                    || e.addr_count == 0)
            {
                getout(0);
            }
            reovim_not_exiting(saved);
            win_close(
                win,
                !super::ex_cmds_retired::buf_hide(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BUFFER),
                ) || e.forceit != 0,
                e.forceit != 0,
            );
        }
    }
}
pub(crate) fn reovim_ex_quitall(e: &mut ExCommand<'_>) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if reovim_cmd_before_quit_all(e.as_mut_ptr()) == 0 {
            return;
        }
        let saved = reovim_base::editor_globals::exiting();
        reovim_base::editor_globals::set_exiting(true);
        if e.forceit != 0 || !reovim_cmd_changed_any(false, false) {
            getout(0);
        }
        reovim_not_exiting(saved);
    }
}
/// # Safety
/// Window and optional tab remain live; changed-buffer dialogs may invalidate the buffer reference.
pub unsafe extern "C-unwind" fn reovim_ex_window_close(
    force: i32,
    win: *mut c_void,
    tab: *mut c_void,
) {
    // SAFETY: `win` is a live `win_T*` and `tab` is null or a live `tabpage_T*` on the main thread.
    unsafe {
        if super::ex_docmd_retired::is_aucmd_win(win) {
            emsg(editing_error_text(3));
            return;
        }
        if !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::FLOATING)
            && crate::command::ex_docmd_retired::window_layout_locked(id(5))
        {
            return;
        }
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BUFFER);
        let mut hide = super::ex_cmds_retired::bufIsChanged(buffer)
            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::WINDOWS)
                <= 1;
        if hide && !super::ex_cmds_retired::buf_hide(buffer) && force == 0 {
            if (*super::buffer_commands::confirm() != 0
                || *super::buffer_commands::modifier_flags() & id(6) != 0)
                && *super::buffer_commands::write() != 0
            {
                let mut reference = BufferReference::default();
                super::ex_cmds_retired::set_bufref((&raw mut reference).cast(), buffer);
                reovim_cmd_dialog_changed(buffer, false);
                if super::ex_cmds_retired::bufref_valid((&raw mut reference).cast())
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
pub fn reovim_do_exmode() {
    // SAFETY: Main-thread Ex mode state globals are initialized.
    unsafe {
        reovim_base::editor_globals::set_exmode_active(true);
        *normal_native::state() = id(7);
        super::ex_docmd_retired::may_trigger_modechanged();
        // Global execution resumes at its caller after switching to Ex mode.
        if reovim_base::editor_globals::global_busy() != 0 {
            return;
        }
        let saved = reovim_base::editor_globals::msg_scroll();
        reovim_base::editor_globals::adjust_redrawing_disabled(1);
        reovim_base::editor_globals::adjust_no_wait_return(1); // message dispatch uses the Native text, without error severity.
        super::ex_docmd_retired::msg(editing_error_text(0), 0);
        while reovim_base::editor_globals::exmode_active() {
            if reovim_base::editor_globals::ex_normal_busy() > 0
                && (*normal_native::type_buffer()).length == 0
            {
                reovim_base::editor_globals::set_exmode_active(false);
                break;
            }
            reovim_base::editor_globals::set_msg_scroll(1);
            reovim_base::editor_globals::set_need_wait_return(false);
            *editing_native::pressed_return() = false;
            reovim_base::editor_globals::set_ex_no_reprint(false);
            let tick =
                super::ex_docmd_retired::reovim_editing_changedtick(*super::ranges::buffer());
            let row = reovim_base::editor_globals::msg_row();
            let line = (*cursor()).line;
            reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
            super::services::command(
                ptr::null_mut(),
                editing_native::ex_getter(),
                ptr::null_mut(),
                0,
            );
            reovim_base::editor_globals::set_lines_left(*super::navigation::rows() - 1);
            if (line != (*cursor()).line
                || tick
                    != super::ex_docmd_retired::reovim_editing_changedtick(*super::ranges::buffer()))
                && !reovim_base::editor_globals::ex_no_reprint()
            {
                if reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
                    .read(reovim_state::typed_refs::buf::MLFLAGS)
                    & id(8)
                    != 0
                {
                    emsg(editing_error_text(1));
                } else {
                    if *editing_native::pressed_return() {
                        super::ex_docmd_retired::msg_scroll_flush();
                        reovim_base::editor_globals::set_msg_row(row);
                        if row == *super::navigation::rows() - 1 {
                            reovim_base::editor_globals::set_msg_row(
                                reovim_base::editor_globals::msg_row() - 1,
                            );
                        }
                    }
                    reovim_base::editor_globals::set_msg_col(0);
                    super::ex_docmd_retired::print_line_no_prefix((*cursor()).line, false, false);
                    super::ex_docmd_retired::msg_clr_eos();
                }
            } else if *editing_native::pressed_return()
                && !reovim_base::editor_globals::ex_no_reprint()
            {
                emsg(editing_error_text(
                    if reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *super::ranges::buffer(),
                    )
                    .read(reovim_state::typed_refs::buf::MLFLAGS)
                        & id(8)
                        != 0
                    {
                        1
                    } else {
                        2
                    },
                ));
            }
        }
        reovim_base::editor_globals::adjust_redrawing_disabled(-1);
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(id(9));
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        reovim_base::editor_globals::set_need_wait_return(false);
        reovim_base::editor_globals::set_msg_scroll(saved);
    }
}
pub(crate) fn reovim_ex_find(e: &mut ExCommand<'_>) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if !editing_native::can_set_buffer(e.forceit) {
            return;
        }
        let name = if *super::ex_docmd_retired::get_findfunc() != 0 {
            reovim_findfunc_file(
                e.arg,
                string_len(e.arg),
                if e.addr_count > 0 { e.line2 } else { 1 },
            )
        } else {
            let mut file = ptr::null_mut();
            let mut search = ptr::null_mut();
            let mut name = super::ex_docmd_retired::find_file_in_path(
                e.arg,
                string_len(e.arg),
                id(10),
                1,
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
                    .read(reovim_state::typed_refs::buf::FULL_NAME),
                &mut file,
                &mut search,
            );
            if e.addr_count > 0 {
                let mut count = e.line2;
                while !name.is_null() {
                    count -= 1;
                    if count <= 0 {
                        break;
                    }
                    reovim_xfree(name.cast());
                    name = super::ex_docmd_retired::find_file_in_path(
                        ptr::null_mut(),
                        0,
                        id(10),
                        0,
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *super::ranges::buffer(),
                        )
                        .read(reovim_state::typed_refs::buf::FULL_NAME),
                        &mut file,
                        &mut search,
                    );
                }
            }
            reovim_xfree(file.cast());
            super::ex_docmd_retired::vim_findfile_cleanup(search);
            name
        };
        if name.is_null() {
            return;
        }
        let typed = e.replace_arg(name);
        reovim_do_exedit(e.as_mut_ptr(), ptr::null_mut());
        e.replace_arg(typed);
        reovim_xfree(name.cast());
    }
}
pub(crate) fn reovim_ex_preview_edit(e: &mut ExCommand<'_>) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let win = *super::ranges::window();
        reovim_ex_prepare_preview();
        reovim_do_exedit(e.as_mut_ptr(), ptr::null_mut());
        reovim_ex_back_window(win);
    }
}

/// # Safety
/// Editing/autocommand callbacks may replace current state; cleanup state is initialized by the matching Native callback before use.
pub unsafe extern "C-unwind" fn reovim_do_exedit(e: *mut Exarg, old: *mut c_void) {
    // SAFETY: `e` is a valid `Exarg*` and `old` is null or a live `win_T*` on the main thread.
    unsafe {
        if reovim_base::editor_globals::exmode_active() && matches_command((*e).cmdidx, &[11, 12]) {
            reovim_base::editor_globals::set_exmode_active(false);
            *editing_native::pressed_return() = false;
            if super::ex_docmd_retired::reovim_editing_cmdline_ui() {
                editing_native::leave_cmdline();
            }
            if *(*e).arg == 0 {
                if reovim_base::editor_globals::global_busy() != 0 {
                    if !(*e).nextcmd.is_null() {
                        super::ex_docmd_retired::stuffReadbuff((*e).nextcmd);
                        (*e).nextcmd = ptr::null_mut();
                    }
                    let disabled = reovim_base::editor_globals::redrawing_disabled();
                    reovim_base::editor_globals::set_redrawing_disabled(0);
                    let wait = reovim_base::editor_globals::no_wait_return();
                    reovim_base::editor_globals::set_no_wait_return(0);
                    reovim_base::editor_globals::set_need_wait_return(false);
                    let scroll = reovim_base::editor_globals::msg_scroll();
                    reovim_base::editor_globals::set_msg_scroll(0);
                    crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(id(9));
                    reovim_base::editor_globals::set_pending_exmode_active(true);
                    super::ex_docmd_retired::normal_enter(false, true);
                    reovim_base::editor_globals::set_pending_exmode_active(false);
                    reovim_base::editor_globals::set_redrawing_disabled(disabled);
                    reovim_base::editor_globals::set_no_wait_return(wait);
                    reovim_base::editor_globals::set_msg_scroll(scroll);
                }
                return;
            }
        }
        if matches_command((*e).cmdidx, &[13, 14, 15, 16]) && *(*e).arg == 0 {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
            super::ex_docmd_retired::do_ecmd(
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                e,
                id(17),
                id(18) + if (*e).forceit != 0 { id(19) } else { 0 },
                if old.is_null() {
                    *super::ranges::window()
                } else {
                    ptr::null_mut()
                },
            );
        } else if !matches_command((*e).cmdidx, &[20, 21]) || *(*e).arg != 0 {
            if *(*e).arg != 0 && super::ex_docmd_retired::text_or_buf_locked() {
                return;
            }
            let readonly = reovim_base::editor_globals::readonlymode();
            if matches_command((*e).cmdidx, &[12, 22]) {
                reovim_base::editor_globals::set_readonlymode(true);
            } else if (*e).cmdidx == id(23) {
                reovim_base::editor_globals::set_readonlymode(false);
            }
            if !matches_command((*e).cmdidx, &[24, 25]) {
                crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
            }
            let flags = if super::ex_cmds_retired::buf_hide(*super::ranges::buffer()) {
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
                    *super::ranges::window()
                } else {
                    ptr::null_mut()
                },
            ) == 0
            {
                if !old.is_null() {
                    let hide = super::ex_cmds_retired::bufIsChanged(*super::ranges::buffer())
                        && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *super::ranges::buffer(),
                        )
                        .read(reovim_state::typed_refs::buf::WINDOWS)
                            <= 1;
                    if !hide || super::ex_cmds_retired::buf_hide(*super::ranges::buffer()) {
                        let mut cleanup = crate::ex_eval::cleanup::Cleanup::default();
                        super::ex_docmd_retired::enter_cleanup(&mut cleanup);
                        win_close(
                            *super::ranges::window(),
                            !hide && !super::ex_cmds_retired::buf_hide(*super::ranges::buffer()),
                            false,
                        );
                        super::ex_docmd_retired::leave_cleanup(&mut cleanup);
                    }
                }
            } else if reovim_base::editor_globals::readonlymode()
                && reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
                    .read(reovim_state::typed_refs::buf::WINDOWS)
                    == 1
            {
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
                    .write(reovim_state::typed_refs::buf::READONLY, 1);
            }
            reovim_base::editor_globals::set_readonlymode(readonly);
        } else {
            if !(*e).do_ecmd_cmd.is_null() {
                crate::command::ex_docmd_retired::do_cmdline_cmd((*e).do_ecmd_cmd);
            }
            let invalid =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(*super::ranges::window())
                    .read(reovim_state::typed_refs::win::ARG_IDX_INVALID);
            super::ex_docmd_retired::check_arg_idx(*super::ranges::window());
            if invalid
                != reovim_state::typed_refs::WindowRef::from_raw_unchecked(*super::ranges::window())
                    .read(reovim_state::typed_refs::win::ARG_IDX_INVALID)
            {
                crate::command::ex_docmd_retired::maketitle();
            }
        }
        if !old.is_null()
            && *(*e).arg != 0
            && *super::ranges::window() != old
            && crate::command::ex_docmd_retired::win_valid(old)
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(old)
                .read(reovim_state::typed_refs::win::BUFFER)
                != *super::ranges::buffer()
            && *super::buffer_commands::modifier_flags() & id(29) == 0
        {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(old).write(
                reovim_state::typed_refs::win::ALT_FNUM,
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(*super::ranges::buffer())
                    .read(reovim_state::typed_refs::buf::NUMBER),
            );
        }
        reovim_base::editor_globals::set_ex_no_reprint(true);
    }
}
fn matches_command(command: i32, indices: &[usize]) -> bool {
    indices.iter().any(|i| command == id(*i))
}
pub(crate) fn reovim_ex_splitview(e: &mut ExCommand<'_>) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let old = *super::ranges::window();
        let typed = e.arg;
        let mut name = ptr::null_mut();
        let tab = matches_command(e.cmdidx, &[15, 30, 14]);
        if crate::storage::buffer::bt_quickfix(*super::ranges::buffer())
            && *super::buffer_commands::modifier_tab() == 0
        {
            if e.cmdidx == id(20) {
                e.set_cmdidx(id(13));
            }
            if e.cmdidx == id(21) {
                e.set_cmdidx(id(16));
            }
        }
        'split: {
            if matches_command(e.cmdidx, &[31, 30]) {
                if *super::ex_docmd_retired::get_findfunc() != 0 {
                    name = reovim_findfunc_file(
                        e.arg,
                        string_len(e.arg),
                        if e.addr_count > 0 { e.line2 } else { 1 },
                    );
                } else {
                    let mut file = ptr::null_mut();
                    let mut search = ptr::null_mut();
                    name = super::ex_docmd_retired::find_file_in_path(
                        e.arg,
                        string_len(e.arg),
                        id(10),
                        1,
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *super::ranges::buffer(),
                        )
                        .read(reovim_state::typed_refs::buf::FULL_NAME),
                        &mut file,
                        &mut search,
                    );
                    reovim_xfree(file.cast());
                    super::ex_docmd_retired::vim_findfile_cleanup(search);
                }
                if name.is_null() {
                    break 'split;
                }
                e.replace_arg(name);
            }
            if tab {
                let after = if *super::buffer_commands::modifier_tab() != 0 {
                    *super::buffer_commands::modifier_tab()
                } else if e.addr_count == 0 {
                    0
                } else {
                    e.line2 + 1
                };
                if !super::ex_docmd_retired::win_new_tabpage(after, e.arg, true, ptr::null_mut())
                    .is_null()
                {
                    reovim_do_exedit(e.as_mut_ptr(), old);
                    crate::autocmd::apply_autocmds(
                        id(32),
                        ptr::null(),
                        ptr::null(),
                        false,
                        *super::ranges::buffer(),
                    );
                    if *super::ranges::window() != old
                        && crate::command::ex_docmd_retired::win_valid(old)
                        && reovim_state::typed_refs::WindowRef::from_raw_unchecked(old)
                            .read(reovim_state::typed_refs::win::BUFFER)
                            != *super::ranges::buffer()
                        && *super::buffer_commands::modifier_flags() & id(29) == 0
                    {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(old).write(
                            reovim_state::typed_refs::win::ALT_FNUM,
                            reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *super::ranges::buffer(),
                            )
                            .read(reovim_state::typed_refs::buf::NUMBER),
                        );
                    }
                }
            } else if editing_native::split(
                if e.addr_count > 0 { e.line2 } else { 0 },
                if *e.cmd == b'v' { id(33) } else { 0 },
            ) != 0
            {
                if !e.arg().is_empty() {
                    let cur = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *super::ranges::window(),
                    );
                    cur.write(reovim_state::typed_refs::win::SCROLLBIND, 0);
                    cur.write(reovim_state::typed_refs::win::CURSORBIND, 0);
                } else {
                    super::ex_docmd_retired::do_check_scrollbind(false);
                }
                reovim_do_exedit(e.as_mut_ptr(), old);
            }
        }
        e.replace_arg(typed);
        reovim_xfree(name.cast());
    }
}
