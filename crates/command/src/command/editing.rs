//! Exit, window-close, Ex-mode and file-find controllers borrow live Native state.
use super::ranges::{cur_buffer, cur_window, live_buffer, live_window};
use super::{
    buffer_commands::{
        BufferReference, reovim_cmd_changed_any, reovim_cmd_check_changed,
        reovim_cmd_dialog_changed,
    },
    display::reovim_not_exiting,
    filename::reovim_findfunc_file,
    lifecycle::{
        exit_editor, quit_is_vetoed, reovim_cmd_before_quit_all, reovim_cmd_check_more,
        report_text_lock,
    },
    navigation::{reovim_ex_back_window, reovim_ex_prepare_preview},
    operations::cursor,
    ranges::Exarg,
};
use crate::command::ex_docmd_retired::{editing_native, normal_native};
use crate::{
    allocation::reovim_xfree,
    garray::string_len,
    message::emsg,
    value::window::{control::only_one_window, frame, host},
};
use core::{
    ffi::{CStr, c_void},
    mem,
    ptr::{self, NonNull},
};
use reovim_features::ex_command::ExCommand;
use reovim_features::upcall_exports::{
    reovim_upcall_feat_cmp_curbuf_locked as curbuf_locked,
    reovim_upcall_feat_cmp_text_locked as text_locked,
};
use reovim_state::typed_refs::{LiveTabpage, LiveWindow, LiveWindowMut, buf, win};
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
    if quit_is_blocked() {
        return;
    }
    let force = e.forceit != 0;
    let saved = reovim_base::editor_globals::exiting();
    if reovim_cmd_check_more(false, force) == 1 && only_one_window() {
        reovim_base::editor_globals::set_exiting(true);
    }
    // SAFETY: `e` is the running command, and the current window and buffer are live.
    let stay = unsafe {
        (e.cmdidx == id(1) || super::ex_cmds_retired::bufIsChanged(cur_buffer()))
            && super::ex_docmd_retired::do_write(e.as_mut_ptr()) == 0
    } || quit_is_vetoed(live_window(), false, force)
        || reovim_cmd_check_more(true, force) == 0
        || (only_one_window() && reovim_cmd_changed_any(force, false));
    if stay {
        reovim_not_exiting(saved);
        return;
    }
    if only_one_window() {
        exit_editor(0);
    }
    reovim_not_exiting(saved);
    frame::win_close(
        host::curwin_live(),
        !frame::buf_hide(live_window().buffer()),
        force,
    );
}
pub(crate) fn reovim_ex_quit(e: &mut ExCommand<'_>) {
    if quit_is_blocked() {
        return;
    }
    let force = e.forceit != 0;
    let target = if e.addr_count > 0 {
        let nth = usize::try_from(e.line2.saturating_sub(1)).unwrap_or(0);
        let mut windows = host::windows_live_iter();
        // A number past the last window means the last one.
        let mut target = windows.next().expect("a tab page has a window");
        for next in windows.take(nth) {
            target = next;
        }
        target
    } else {
        live_window()
    };
    if curbuf_locked() || quit_is_vetoed(target, false, force) {
        return;
    }
    let saved = reovim_base::editor_globals::exiting();
    if reovim_cmd_check_more(false, force) == 1 && only_one_window() {
        reovim_base::editor_globals::set_exiting(true);
    }
    let flags = if super::buffer_commands::autowrite_all() != 0 {
        id(2)
    } else {
        0
    } | if force { id(3) } else { 0 }
        | id(4);
    // SAFETY: `quit_is_vetoed` found the window still open, with a live buffer.
    let stay = (!frame::buf_hide(target.buffer())
        && unsafe { reovim_cmd_check_changed(target.read(win::BUFFER), flags) })
        || reovim_cmd_check_more(true, force) == 0
        || (only_one_window() && reovim_cmd_changed_any(force, true));
    if stay {
        reovim_not_exiting(saved);
        return;
    }
    if only_one_window() && (host::firstwin_live() == host::lastwin_live() || e.addr_count == 0) {
        exit_editor(0);
    }
    reovim_not_exiting(saved);
    frame::win_close(
        Some(target),
        !frame::buf_hide(target.buffer()) || force,
        force,
    );
}
pub(crate) fn reovim_ex_quitall(e: &mut ExCommand<'_>) {
    if !reovim_cmd_before_quit_all(e.forceit != 0) {
        return;
    }
    let saved = reovim_base::editor_globals::exiting();
    reovim_base::editor_globals::set_exiting(true);
    if e.forceit != 0 || !reovim_cmd_changed_any(false, false) {
        exit_editor(0);
    }
    reovim_not_exiting(saved);
}
/// Whether the command-line window or a text lock stops a quit command. The window is asked to
/// close, the lock is reported.
fn quit_is_blocked() -> bool {
    if reovim_base::editor_globals::cmdwin_type() != 0 {
        reovim_base::editor_globals::set_cmdwin_result(id(0));
        return true;
    }
    report_text_lock()
}
/// [`close_window`] for callers that hold raw pointers.
///
/// # Safety
/// `win` is null or a live window, and `tab` is null or the live tab page that holds it.
pub unsafe extern "C-unwind" fn reovim_ex_window_close(
    force: i32,
    win: *mut c_void,
    tab: *mut c_void,
) {
    // SAFETY: The caller passes null or a live window, and null or a live tab page.
    let (win, tab) = unsafe { (LiveWindow::from_raw(win), LiveTabpage::from_raw(tab)) };
    if let Some(win) = win {
        close_window(force != 0, win, tab);
    }
}

/// Closes `win`, in tab page `tab` when that is not the current one. A changed buffer that would
/// be lost is asked about or keeps the window open.
pub(crate) fn close_window(force: bool, win: LiveWindow<'_>, tab: Option<LiveTabpage<'_>>) {
    // SAFETY: `win` is live.
    if unsafe { super::ex_docmd_retired::is_aucmd_win(win.as_ptr()) } {
        crate::message::emsg_cstr(c"E813: Cannot close autocmd window");
        return;
    }
    if !win.is_floating() && crate::command::ex_docmd_retired::window_layout_locked(id(5)) {
        return;
    }
    let buffer = win.read(win::BUFFER);
    // SAFETY: A live window shows a live buffer. The dialog may delete it, which the reference
    // tells.
    let hide = unsafe {
        let mut hide = super::ex_cmds_retired::bufIsChanged(buffer)
            && win.buffer().is_some_and(|b| b.read(buf::WINDOWS) <= 1);
        if hide && !frame::buf_hide(win.buffer()) && !force {
            let ask = super::buffer_commands::confirm() != 0
                || super::buffer_commands::modifier_flags() & id(6) != 0;
            if !ask || super::buffer_commands::write() == 0 {
                super::ex_cmds_retired::no_write_message();
                return;
            }
            let mut reference = BufferReference::default();
            super::ex_cmds_retired::set_bufref((&raw mut reference).cast(), buffer);
            reovim_cmd_dialog_changed(buffer, false);
            if super::ex_cmds_retired::bufref_valid((&raw mut reference).cast())
                && super::ex_cmds_retired::bufIsChanged(buffer)
            {
                return;
            }
            hide = false;
        }
        hide
    };
    let free = !hide && !frame::buf_hide(win.buffer());
    match tab {
        None => {
            frame::win_close(Some(win), free, force);
        }
        Some(tab) => {
            frame::win_close_othertab(Some(win), i32::from(free), Some(tab), force);
        }
    }
}
/// # Safety
/// Ex-mode command callbacks may replace buffers/windows; each cursor/tick query reads current Native state.
pub fn reovim_do_exmode() {
    // SAFETY: Main-thread Ex mode state globals are initialized.
    unsafe {
        reovim_base::editor_globals::set_exmode_active(true);
        normal_native::set_state(id(7));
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
            super::ex_docmd_retired::set_ex_pressedreturn(false);
            reovim_base::editor_globals::set_ex_no_reprint(false);
            let tick = live_buffer().changedtick();
            let row = reovim_base::editor_globals::msg_row();
            let line = (*cursor()).line;
            reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
            super::services::command(
                ptr::null_mut(),
                editing_native::ex_getter(),
                ptr::null_mut(),
                0,
            );
            reovim_base::editor_globals::set_lines_left(super::navigation::rows() - 1);
            if (line != (*cursor()).line || tick != live_buffer().changedtick())
                && !reovim_base::editor_globals::ex_no_reprint()
            {
                if crate::command::ranges::live_buffer()
                    .read(reovim_state::typed_refs::buf::MLFLAGS)
                    & id(8)
                    != 0
                {
                    emsg(editing_error_text(1));
                } else {
                    if super::ex_docmd_retired::ex_pressedreturn() {
                        super::ex_docmd_retired::msg_scroll_flush();
                        reovim_base::editor_globals::set_msg_row(row);
                        if row == super::navigation::rows() - 1 {
                            reovim_base::editor_globals::set_msg_row(
                                reovim_base::editor_globals::msg_row() - 1,
                            );
                        }
                    }
                    reovim_base::editor_globals::set_msg_col(0);
                    super::ex_docmd_retired::print_line_no_prefix((*cursor()).line, false, false);
                    super::ex_docmd_retired::msg_clr_eos();
                }
            } else if super::ex_docmd_retired::ex_pressedreturn()
                && !reovim_base::editor_globals::ex_no_reprint()
            {
                emsg(editing_error_text(
                    if crate::command::ranges::live_buffer()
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
        crate::upcalls_ui::reovim_upcall_l6s_redraw_all_later(id(9));
        crate::upcalls_ui::reovim_upcall_l6s_update_screen();
        reovim_base::editor_globals::set_need_wait_return(false);
        reovim_base::editor_globals::set_msg_scroll(saved);
    }
}
/// A file name the search for `:find` allocated.
struct FoundFile(NonNull<u8>);

impl FoundFile {
    /// The name with its NUL.
    fn text_mut(&mut self) -> &mut [u8] {
        // SAFETY: The name is owned, writable and NUL-terminated.
        unsafe {
            let len = CStr::from_ptr(self.0.as_ptr().cast())
                .to_bytes_with_nul()
                .len();
            core::slice::from_raw_parts_mut(self.0.as_ptr(), len)
        }
    }
}

impl Drop for FoundFile {
    fn drop(&mut self) {
        // SAFETY: The name is owned and freed once.
        unsafe { reovim_xfree(self.0.as_ptr().cast()) };
    }
}

/// Match number `nth` of the argument in 'findfunc' or 'path'. A failure is reported.
fn find_command_file(e: &mut ExCommand<'_>, nth: i32) -> Option<FoundFile> {
    let len = e.arg().len();
    // SAFETY: The argument is writable NUL-terminated text of `len` bytes. The search state is
    // this function's own, and its parts are freed once.
    let name = unsafe {
        if *super::ex_docmd_retired::get_findfunc() != 0 {
            let count = if e.addr_count > 0 { e.line2 } else { 1 };
            reovim_findfunc_file(e.arg, len, count)
        } else {
            let mut file = ptr::null_mut();
            let mut search = ptr::null_mut();
            let mut next = |arg, len, first| {
                super::ex_docmd_retired::find_file_in_path(
                    arg,
                    len,
                    id(10),
                    first,
                    live_buffer().read(buf::FULL_NAME),
                    &mut file,
                    &mut search,
                )
            };
            let mut name = next(e.arg, len, 1);
            for _ in 1..nth {
                if name.is_null() {
                    break;
                }
                reovim_xfree(name.cast());
                name = next(ptr::null_mut(), 0, 0);
            }
            reovim_xfree(file.cast());
            super::ex_docmd_retired::vim_findfile_cleanup(search);
            name
        }
    };
    NonNull::new(name).map(FoundFile)
}

pub(crate) fn reovim_ex_find(e: &mut ExCommand<'_>) {
    if !editing_native::can_set_buffer(e.forceit) {
        return;
    }
    let nth = if e.addr_count > 0 { e.line2 } else { 1 };
    if let Some(mut file) = find_command_file(e, nth) {
        e.with_arg(file.text_mut(), |e| edit_command(e, ptr::null_mut()));
    }
}
pub(crate) fn reovim_ex_preview_edit(e: &mut ExCommand<'_>) {
    let win = cur_window();
    reovim_ex_prepare_preview();
    edit_command(e, ptr::null_mut());
    reovim_ex_back_window(win);
}

/// [`edit_command`] for callers that hold the C record.
///
/// # Safety
/// `e` is the running command as `ExCommand::new` wants it, and `old` is null or a window pointer.
pub unsafe extern "C-unwind" fn reovim_do_exedit(e: *mut Exarg, old: *mut c_void) {
    // SAFETY: The caller contract is the one of `ExCommand::new`.
    edit_command(&mut unsafe { ExCommand::new(&mut *e) }, old);
}

/// Runs `:edit`, `:visual`, `:view` and the commands that split first. `old` is the window that was
/// current before such a split, or null.
pub(crate) fn edit_command(e: &mut ExCommand<'_>, old: *mut c_void) {
    if reovim_base::editor_globals::exmode_active() && matches_command(e.cmdidx, &[11, 12]) {
        reovim_base::editor_globals::set_exmode_active(false);
        super::ex_docmd_retired::set_ex_pressedreturn(false);
        if super::ex_docmd_retired::reovim_editing_cmdline_ui() {
            editing_native::leave_cmdline();
        }
        if e.arg().is_empty() {
            if reovim_base::editor_globals::global_busy() != 0 {
                visit_in_normal_mode(e);
            }
            return;
        }
    }
    let force = if e.forceit != 0 { id(19) } else { 0 };
    let previous = if old.is_null() {
        cur_window()
    } else {
        ptr::null_mut()
    };
    if matches_command(e.cmdidx, &[13, 14, 15, 16]) && e.arg().is_empty() {
        // SAFETY: `e` is the running command and `previous` is null or the current window.
        unsafe {
            super::ex_docmd_retired::setpcmark();
            super::ex_docmd_retired::do_ecmd(
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                e.as_mut_ptr(),
                id(17),
                id(18) + force,
                previous,
            );
        }
    } else if !matches_command(e.cmdidx, &[20, 21]) || !e.arg().is_empty() {
        // SAFETY: The lock state belongs to the editor main thread.
        if !e.arg().is_empty() && unsafe { super::ex_docmd_retired::text_or_buf_locked() } {
            return;
        }
        edit_argument(e, old, previous, force);
    } else {
        // SAFETY: `+cmd` is null or NUL-terminated, and the current window is live.
        unsafe {
            if !e.do_ecmd_cmd.is_null() {
                crate::command::ex_docmd_retired::do_cmdline_cmd(e.do_ecmd_cmd);
            }
            let invalid = live_window().read(win::ARG_IDX_INVALID);
            super::ex_docmd_retired::check_arg_idx(cur_window());
            if invalid != live_window().read(win::ARG_IDX_INVALID) {
                crate::command::ex_docmd_retired::maketitle();
            }
        }
    }
    if !old.is_null() && !e.arg().is_empty() {
        set_alternate_file(old);
    }
    reovim_base::editor_globals::set_ex_no_reprint(true);
}

/// `:visual` on a line of `:global` in Ex mode: Normal mode runs until `Q` goes back to Ex mode.
fn visit_in_normal_mode(e: &mut ExCommand<'_>) {
    if !e.nextcmd.is_null() {
        // SAFETY: The next command is NUL-terminated text.
        unsafe { super::ex_docmd_retired::stuffReadbuff(e.nextcmd) };
        e.set_next_in_arg(None);
    }
    let disabled = reovim_base::editor_globals::redrawing_disabled();
    reovim_base::editor_globals::set_redrawing_disabled(0);
    let wait = reovim_base::editor_globals::no_wait_return();
    reovim_base::editor_globals::set_no_wait_return(0);
    reovim_base::editor_globals::set_need_wait_return(false);
    let scroll = reovim_base::editor_globals::msg_scroll();
    reovim_base::editor_globals::set_msg_scroll(0);
    crate::upcalls_ui::reovim_upcall_l6s_redraw_all_later(id(9));
    reovim_base::editor_globals::set_pending_exmode_active(true);
    // SAFETY: Normal mode may nest inside an Ex command.
    unsafe { super::ex_docmd_retired::normal_enter(false, true) };
    reovim_base::editor_globals::set_pending_exmode_active(false);
    reovim_base::editor_globals::set_redrawing_disabled(disabled);
    reovim_base::editor_globals::set_no_wait_return(wait);
    reovim_base::editor_globals::set_msg_scroll(scroll);
}

fn edit_argument(e: &mut ExCommand<'_>, old: *mut c_void, previous: *mut c_void, force: i32) {
    let readonly = reovim_base::editor_globals::readonlymode();
    if matches_command(e.cmdidx, &[12, 22]) {
        reovim_base::editor_globals::set_readonlymode(true);
    } else if e.cmdidx == id(23) {
        reovim_base::editor_globals::set_readonlymode(false);
    }
    // SAFETY: The current buffer is live, the argument is NUL-terminated, `e` is the running
    // command and `previous` is null or the current window.
    let edited = unsafe {
        if !matches_command(e.cmdidx, &[24, 25]) {
            super::ex_docmd_retired::setpcmark();
        }
        let flags = if frame::buf_hide(host::curbuf_live()) {
            id(18)
        } else {
            0
        } + force
            + if old.is_null() { 0 } else { id(26) }
            + if e.cmdidx == id(25) { id(27) } else { 0 }
            + if e.cmdidx == id(24) { id(28) } else { 0 };
        let name = if e.cmdidx == id(23) {
            ptr::null_mut()
        } else {
            e.arg
        };
        super::ex_docmd_retired::do_ecmd(
            0,
            name,
            ptr::null_mut(),
            e.as_mut_ptr(),
            e.do_ecmd_lnum,
            flags,
            previous,
        ) != 0
    };
    if !edited {
        if !old.is_null() {
            close_failed_split();
        }
    } else if reovim_base::editor_globals::readonlymode()
        && let Some(mut buffer) = host::curbuf_live_mut()
        && buffer.read(buf::WINDOWS) == 1
    {
        buffer.write(buf::READONLY, 1);
    }
    reovim_base::editor_globals::set_readonlymode(readonly);
}

/// Closes the window a command opened for a file it could not edit.
fn close_failed_split() {
    // SAFETY: The current window and buffer are live, and `cleanup` outlives its scope.
    unsafe {
        let hide = super::ex_cmds_retired::bufIsChanged(cur_buffer())
            && live_buffer().read(buf::WINDOWS) <= 1;
        if !hide || frame::buf_hide(host::curbuf_live()) {
            let mut cleanup = crate::ex_eval::cleanup::Cleanup::default();
            super::ex_docmd_retired::enter_cleanup(&mut cleanup);
            frame::win_close(
                host::curwin_live(),
                !hide && !frame::buf_hide(host::curbuf_live()),
                false,
            );
            super::ex_docmd_retired::leave_cleanup(&mut cleanup);
        }
    }
}

/// Makes the current buffer the alternate file of `old`, unless `:keepalt` is used or `old` is
/// gone, current, or shows the same buffer.
fn set_alternate_file(old: *mut c_void) {
    if cur_window() == old
        || !crate::command::ex_docmd_retired::win_valid(old)
        || super::buffer_commands::modifier_flags() & id(29) != 0
    {
        return;
    }
    // SAFETY: `win_valid` found `old` in the window list.
    if let Some(mut old) = unsafe { LiveWindowMut::from_raw(old) }
        && old.read(win::BUFFER) != cur_buffer()
    {
        old.write(win::ALT_FNUM, live_buffer().number());
    }
}
fn matches_command(command: i32, indices: &[usize]) -> bool {
    indices.iter().any(|i| command == id(*i))
}
pub(crate) fn reovim_ex_splitview(e: &mut ExCommand<'_>) {
    let old = cur_window();
    let tab = matches_command(e.cmdidx, &[15, 30, 14]);
    // SAFETY: The current buffer is live.
    if unsafe { crate::storage::buffer_retired::bt_quickfix(cur_buffer()) }
        && super::buffer_commands::modifier_tab() == 0
    {
        if e.cmdidx == id(20) {
            e.set_cmdidx(id(13));
        }
        if e.cmdidx == id(21) {
            e.set_cmdidx(id(16));
        }
    }
    let open = if tab { open_in_tab } else { open_in_split };
    if matches_command(e.cmdidx, &[31, 30]) {
        if let Some(mut file) = find_command_file(e, 1) {
            e.with_arg(file.text_mut(), |e| open(e, old));
        }
    } else {
        open(e, old);
    }
}

fn open_in_tab(e: &mut ExCommand<'_>, old: *mut c_void) {
    let after = if super::buffer_commands::modifier_tab() != 0 {
        super::buffer_commands::modifier_tab()
    } else if e.addr_count == 0 {
        0
    } else {
        e.line2 + 1
    };
    // SAFETY: The argument is NUL-terminated.
    let page =
        unsafe { super::ex_docmd_retired::win_new_tabpage(after, e.arg, true, ptr::null_mut()) };
    if page.is_null() {
        return;
    }
    edit_command(e, old);
    // SAFETY: The current buffer is live.
    unsafe {
        crate::autocmd::apply_autocmds(id(32), ptr::null(), ptr::null(), false, cur_buffer());
    }
    set_alternate_file(old);
}

fn open_in_split(e: &mut ExCommand<'_>, old: *mut c_void) {
    let size = if e.addr_count > 0 { e.line2 } else { 0 };
    let flags = if e.cmd().first() == Some(&b'v') {
        id(33)
    } else {
        0
    };
    // SAFETY: The current window may be split between two commands.
    if unsafe { editing_native::split(size, flags) } == 0 {
        return;
    }
    if !e.arg().is_empty() {
        let mut current = host::curwin_live_mut().expect("curwin is non-null");
        current.write(win::SCROLLBIND, 0);
        current.write(win::CURSORBIND, 0);
    } else {
        // SAFETY: The windows of the current tab page are live.
        unsafe { super::ex_docmd_retired::do_check_scrollbind(false) };
    }
    edit_command(e, old);
}
