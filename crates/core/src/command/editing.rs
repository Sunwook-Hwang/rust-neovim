//! Exit, window-close, Ex-mode and file-find controllers borrow live Native state.
use super::{
    buffer_commands::{
        BufferReference, reovim_cmd_changed_any, reovim_cmd_check_changed,
        reovim_cmd_dialog_changed,
    },
    display::{DisplayHost, reovim_not_exiting},
    filename::reovim_findfunc_file,
    lifecycle::{reovim_cmd_before_quit, reovim_cmd_before_quit_all, reovim_cmd_check_more},
    lines::Getter,
    navigation::{reovim_ex_back_window, reovim_ex_prepare_preview},
    normal::NormalCommandHost,
    operations::cursor,
    ranges::{Exarg, read},
};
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
#[repr(C)]
pub struct EditingHost {
    pub normal: *const NormalCommandHost,
    pub display: *const DisplayHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub exmode: *mut bool,
    pub pressed_return: *mut bool,
    pub no_reprint: *mut bool,
    pub message_row: *mut i32,
    pub command_row: *mut i32,
    pub lines_left: *mut i32,
    pub ex_getter: Option<Getter>,
    pub mode_changed: unsafe extern "C-unwind" fn(),
    pub tick: unsafe extern "C" fn(*const c_void) -> i64,
    pub flush_scroll: unsafe extern "C-unwind" fn(),
    pub print: unsafe extern "C-unwind" fn(i32, bool, bool),
    pub clear_message: unsafe extern "C-unwind" fn(),
    pub error_text: unsafe extern "C" fn(i32) -> *const u8,
    pub write: unsafe extern "C-unwind" fn(*mut Exarg) -> i32,
    pub close_tab: unsafe extern "C-unwind" fn(*mut c_void, i32, *mut c_void, bool) -> bool,
    pub autocmd_window: unsafe extern "C" fn(*mut c_void) -> bool,
    pub can_set_buffer: unsafe extern "C-unwind" fn(i32) -> bool,
    pub find_option: unsafe extern "C" fn() -> *mut u8,
    pub find_path: unsafe extern "C-unwind" fn(
        *mut u8,
        usize,
        i32,
        i32,
        *mut u8,
        *mut *mut u8,
        *mut *mut u8,
    ) -> *mut u8,
    pub cleanup_search: unsafe extern "C" fn(*mut u8),
    pub global_busy: *const i32,
    pub message: unsafe extern "C-unwind" fn(*const u8, i32) -> bool,
    pub pending_exmode: *mut bool,
    pub readonly: *mut bool,
    pub cmdline_ui: unsafe extern "C" fn() -> bool,
    pub leave_cmdline: unsafe extern "C-unwind" fn(),
    pub stuff: unsafe extern "C" fn(*const u8),
    pub enter_normal: unsafe extern "C-unwind" fn(bool, bool),
    pub edit_buffer: unsafe extern "C-unwind" fn(
        i32,
        *mut u8,
        *mut u8,
        *mut Exarg,
        i32,
        i32,
        *mut c_void,
    ) -> i32,
    pub text_or_buffer_locked: unsafe extern "C-unwind" fn() -> bool,
    pub enter_cleanup: unsafe extern "C-unwind" fn(*mut crate::ex_eval::cleanup::Cleanup),
    pub leave_cleanup: unsafe extern "C-unwind" fn(*mut crate::ex_eval::cleanup::Cleanup),
    pub check_argument: unsafe extern "C" fn(*mut c_void),
    pub new_tab: unsafe extern "C-unwind" fn(i32, *mut u8, bool, *mut *mut c_void) -> *mut c_void,
    pub split: unsafe extern "C-unwind" fn(i32, i32) -> i32,
    pub scrollbind: unsafe extern "C-unwind" fn(bool),
}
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
unsafe fn id(h: &EditingHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &EditingHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
/// # Safety
/// Exit callbacks preserve Native nonreturning behavior and autocommands may change current state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_exit(e: *mut Exarg, host: *const EditingHost) {
    unsafe {
        let h = &*host;
        let n = &*h.normal;
        let l = &*n.lifecycle;
        let nav = &*l.navigation;
        let b = &*l.buffers;
        let r = &*n.range;
        let display = &*h.display;
        if *nav.command_window_type != 0 {
            *nav.command_window_result = id(h, 0);
            return;
        }
        if (nav.text_locked)() {
            (l.locked_message)();
            return;
        }
        let saved = *b.exiting;
        if reovim_cmd_check_more(false, (*e).forceit != 0, l) == 1 && only_one_window() {
            *b.exiting = true;
        }
        if (((*e).cmdidx == id(h, 1) || super::ex_cmds_retired::bufIsChanged(*r.buffer))
            && (h.write)(e) == 0)
            || reovim_cmd_before_quit(*r.window, false, (*e).forceit != 0, l)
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
                *r.window,
                !super::ex_cmds_retired::buf_hide(*field(*r.window, 0, h)),
                (*e).forceit != 0,
            );
        }
    }
}
/// # Safety
/// The selected window follows Native lifetime rules across QuitPre; no borrowed Rust references cross the callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_quit(e: *mut Exarg, host: *const EditingHost) {
    unsafe {
        let h = &*host;
        let n = &*h.normal;
        let l = &*n.lifecycle;
        let nav = &*l.navigation;
        let b = &*l.buffers;
        let r = &*n.range;
        if *nav.command_window_type != 0 {
            *nav.command_window_result = id(h, 0);
            return;
        }
        if (nav.text_locked)() {
            (l.locked_message)();
            return;
        }
        let mut win = *r.window;
        if (*e).addr_count > 0 {
            win = *r.first_window;
            let mut nr = (*e).line2;
            while !read::<*mut c_void>(win, 5, r).is_null() {
                nr -= 1;
                if nr <= 0 {
                    break;
                }
                win = read(win, 5, r);
            }
        }
        if (nav.buffer_locked)() || reovim_cmd_before_quit(win, false, (*e).forceit != 0, l) {
            return;
        }
        let saved = *b.exiting;
        if reovim_cmd_check_more(false, (*e).forceit != 0, l) == 1 && only_one_window() {
            *b.exiting = true;
        }
        let buffer = *field(win, 0, h);
        let flags = if *b.autowrite_all != 0 { id(h, 2) } else { 0 }
            | if (*e).forceit != 0 { id(h, 3) } else { 0 }
            | id(h, 4);
        if (!super::ex_cmds_retired::buf_hide(buffer) && reovim_cmd_check_changed(buffer, flags, b))
            || reovim_cmd_check_more(true, (*e).forceit != 0, l) == 0
            || (only_one_window() && reovim_cmd_changed_any((*e).forceit != 0, true, b))
        {
            reovim_not_exiting(saved, h.display);
        } else {
            if only_one_window() && (*r.first_window == *nav.last_window || (*e).addr_count == 0) {
                getout(0);
            }
            reovim_not_exiting(saved, h.display);
            win_close(
                win,
                !super::ex_cmds_retired::buf_hide(*field(win, 0, h)) || (*e).forceit != 0,
                (*e).forceit != 0,
            );
        }
    }
}
/// # Safety
/// Host state follows the quit-all controller's save/restore contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_quitall(e: *mut Exarg, host: *const EditingHost) {
    unsafe {
        let h = &*host;
        let l = &*(*h.normal).lifecycle;
        let b = &*l.buffers;
        if reovim_cmd_before_quit_all(e, l) == 0 {
            return;
        }
        let saved = *b.exiting;
        *b.exiting = true;
        if (*e).forceit != 0 || !reovim_cmd_changed_any(false, false, b) {
            getout(0);
        }
        reovim_not_exiting(saved, h.display);
    }
}
/// # Safety
/// Window and optional tab remain live; changed-buffer dialogs may invalidate the buffer reference.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_window_close(
    force: i32,
    win: *mut c_void,
    tab: *mut c_void,
    host: *const EditingHost,
) {
    unsafe {
        let h = &*host;
        let l = &*(*h.normal).lifecycle;
        let b = &*l.buffers;
        let nav = &*l.navigation;
        if (h.autocmd_window)(win) {
            emsg(editing_error_text(3));
            return;
        }
        if !*field::<bool>(win, 1, h) && (nav.layout_locked)(id(h, 5)) {
            return;
        }
        let buffer = *field(win, 0, h);
        let mut hide =
            super::ex_cmds_retired::bufIsChanged(buffer) && *field::<i32>(buffer, 2, h) <= 1;
        if hide && !super::ex_cmds_retired::buf_hide(buffer) && force == 0 {
            if (*b.confirm != 0 || *b.modifier_flags & id(h, 6) != 0) && *b.write != 0 {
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
            (h.close_tab)(win, i32::from(free), tab, force != 0);
        }
    }
}
/// # Safety
/// Ex-mode command callbacks may replace buffers/windows; each cursor/tick query reads current Native state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_exmode(host: *const EditingHost) {
    unsafe {
        let h = &*host;
        let n = &*h.normal;
        let r = &*n.range;
        let l = &*n.lifecycle;
        let b = &*l.buffers;
        let display = &*h.display;
        let nav = &*l.navigation;
        *h.exmode = true;
        *n.state = id(h, 7);
        (h.mode_changed)();
        // Global execution resumes at its caller after switching to Ex mode.
        if *h.global_busy != 0 {
            return;
        }
        let saved = *n.scroll;
        *display.disabled += 1;
        *b.no_wait += 1; // message dispatch uses the Native text, without error severity.
        (h.message)(editing_error_text(0), 0);
        while *h.exmode {
            if *n.normal_busy > 0 && (*n.type_buffer).length == 0 {
                *h.exmode = false;
                break;
            }
            *n.scroll = 1;
            *display.wait_return = false;
            *h.pressed_return = false;
            *h.no_reprint = false;
            let tick = (h.tick)(*r.buffer);
            let row = *h.message_row;
            let line = (*cursor(&*n.operations)).line;
            *h.command_row = *h.message_row;
            ((*n.services).command)(ptr::null_mut(), h.ex_getter, ptr::null_mut(), 0);
            *h.lines_left = *nav.rows - 1;
            if (line != (*cursor(&*n.operations)).line || tick != (h.tick)(*r.buffer))
                && !*h.no_reprint
            {
                if *field::<i32>(*r.buffer, 3, h) & id(h, 8) != 0 {
                    emsg(editing_error_text(1));
                } else {
                    if *h.pressed_return {
                        (h.flush_scroll)();
                        *h.message_row = row;
                        if row == *nav.rows - 1 {
                            *h.message_row -= 1;
                        }
                    }
                    *b.message_col = 0;
                    (h.print)((*cursor(&*n.operations)).line, false, false);
                    (h.clear_message)();
                }
            } else if *h.pressed_return && !*h.no_reprint {
                emsg(editing_error_text(
                    if *field::<i32>(*r.buffer, 3, h) & id(h, 8) != 0 {
                        1
                    } else {
                        2
                    },
                ));
            }
        }
        *display.disabled -= 1;
        *b.no_wait -= 1;
        crate::screen::reovim_redraw_all_later(id(h, 9), crate::host_tables::screen());
        crate::screen::update_screen();
        *display.wait_return = false;
        *n.scroll = saved;
    }
}
/// # Safety
/// Finder allocations and the transient argument retain Native ownership through the edit callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_find(e: *mut Exarg, host: *const EditingHost) {
    unsafe {
        let h = &*host;
        let n = &*h.normal;
        let r = &*n.range;
        let alloc = (*(*r.lookup).arguments).allocation;
        if !(h.can_set_buffer)((*e).forceit) {
            return;
        }
        let name = if *(h.find_option)() != 0 {
            reovim_findfunc_file(
                (*e).arg,
                string_len((*e).arg),
                if (*e).addr_count > 0 { (*e).line2 } else { 1 },
                n.filename,
            )
        } else {
            let mut file = ptr::null_mut();
            let mut search = ptr::null_mut();
            let mut name = (h.find_path)(
                (*e).arg,
                string_len((*e).arg),
                id(h, 10),
                1,
                *field(*r.buffer, 4, h),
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
                    name = (h.find_path)(
                        ptr::null_mut(),
                        0,
                        id(h, 10),
                        0,
                        *field(*r.buffer, 4, h),
                        &mut file,
                        &mut search,
                    );
                }
            }
            reovim_xfree(file.cast(), alloc);
            (h.cleanup_search)(search);
            name
        };
        if name.is_null() {
            return;
        }
        (*e).arg = name;
        reovim_do_exedit(e, ptr::null_mut(), h);
        reovim_xfree(name.cast(), alloc);
    }
}
/// # Safety
/// Native preview helpers and editor preserve the saved window identity.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_preview_edit(e: *mut Exarg, host: *const EditingHost) {
    unsafe {
        let h = &*host;
        let nav = (*(*h.normal).lifecycle).navigation;
        let win = *(*(*h.normal).range).window;
        reovim_ex_prepare_preview(nav);
        reovim_do_exedit(e, ptr::null_mut(), h);
        reovim_ex_back_window(win, nav);
    }
}

/// # Safety
/// Editing/autocommand callbacks may replace current state; cleanup state is initialized by the matching Native callback before use.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_exedit(
    e: *mut Exarg,
    old: *mut c_void,
    host: *const EditingHost,
) {
    unsafe {
        let h = &*host;
        let n = &*h.normal;
        let r = &*n.range;
        let l = &*n.lifecycle;
        let b = &*l.buffers;
        let nav = &*l.navigation;
        let display = &*h.display;
        if *h.exmode && matches_command((*e).cmdidx, h, &[11, 12]) {
            *h.exmode = false;
            *h.pressed_return = false;
            if (h.cmdline_ui)() {
                (h.leave_cmdline)();
            }
            if *(*e).arg == 0 {
                if *h.global_busy != 0 {
                    if !(*e).nextcmd.is_null() {
                        (h.stuff)((*e).nextcmd);
                        (*e).nextcmd = ptr::null_mut();
                    }
                    let disabled = *display.disabled;
                    *display.disabled = 0;
                    let wait = *b.no_wait;
                    *b.no_wait = 0;
                    *display.wait_return = false;
                    let scroll = *n.scroll;
                    *n.scroll = 0;
                    crate::screen::reovim_redraw_all_later(id(h, 9), crate::host_tables::screen());
                    *h.pending_exmode = true;
                    (h.enter_normal)(false, true);
                    *h.pending_exmode = false;
                    *display.disabled = disabled;
                    *b.no_wait = wait;
                    *n.scroll = scroll;
                }
                return;
            }
        }
        if matches_command((*e).cmdidx, h, &[13, 14, 15, 16]) && *(*e).arg == 0 {
            setpcmark();
            (h.edit_buffer)(
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                e,
                id(h, 17),
                id(h, 18) + if (*e).forceit != 0 { id(h, 19) } else { 0 },
                if old.is_null() {
                    *r.window
                } else {
                    ptr::null_mut()
                },
            );
        } else if !matches_command((*e).cmdidx, h, &[20, 21]) || *(*e).arg != 0 {
            if *(*e).arg != 0 && (h.text_or_buffer_locked)() {
                return;
            }
            let readonly = *h.readonly;
            if matches_command((*e).cmdidx, h, &[12, 22]) {
                *h.readonly = true;
            } else if (*e).cmdidx == id(h, 23) {
                *h.readonly = false;
            }
            if !matches_command((*e).cmdidx, h, &[24, 25]) {
                setpcmark();
            }
            let flags = if super::ex_cmds_retired::buf_hide(*r.buffer) {
                id(h, 18)
            } else {
                0
            } + if (*e).forceit != 0 { id(h, 19) } else { 0 }
                + if !old.is_null() { id(h, 26) } else { 0 }
                + if (*e).cmdidx == id(h, 25) {
                    id(h, 27)
                } else {
                    0
                }
                + if (*e).cmdidx == id(h, 24) {
                    id(h, 28)
                } else {
                    0
                };
            if (h.edit_buffer)(
                0,
                if (*e).cmdidx == id(h, 23) {
                    ptr::null_mut()
                } else {
                    (*e).arg
                },
                ptr::null_mut(),
                e,
                (*e).do_ecmd_lnum,
                flags,
                if old.is_null() {
                    *r.window
                } else {
                    ptr::null_mut()
                },
            ) == 0
            {
                if !old.is_null() {
                    let hide = super::ex_cmds_retired::bufIsChanged(*r.buffer)
                        && *field::<i32>(*r.buffer, 2, h) <= 1;
                    if !hide || super::ex_cmds_retired::buf_hide(*r.buffer) {
                        let mut cleanup =
                            mem::MaybeUninit::<crate::ex_eval::cleanup::Cleanup>::uninit();
                        (h.enter_cleanup)(cleanup.as_mut_ptr());
                        win_close(
                            *r.window,
                            !hide && !super::ex_cmds_retired::buf_hide(*r.buffer),
                            false,
                        );
                        (h.leave_cleanup)(cleanup.as_mut_ptr());
                    }
                }
            } else if *h.readonly && *field::<i32>(*r.buffer, 2, h) == 1 {
                *field::<i32>(*r.buffer, 5, h) = 1;
            }
            *h.readonly = readonly;
        } else {
            if !(*e).do_ecmd_cmd.is_null() {
                (nav.command)((*e).do_ecmd_cmd);
            }
            let invalid = *field::<i32>(*r.window, 6, h);
            (h.check_argument)(*r.window);
            if invalid != *field::<i32>(*r.window, 6, h) {
                (display.title)();
            }
        }
        if !old.is_null()
            && *(*e).arg != 0
            && *r.window != old
            && (nav.valid_window)(old)
            && *field::<*mut c_void>(old, 0, h) != *r.buffer
            && *b.modifier_flags & id(h, 29) == 0
        {
            *field::<i32>(old, 7, h) = read(*r.buffer, 3, r);
        }
        *h.no_reprint = true;
    }
}
unsafe fn matches_command(command: i32, h: &EditingHost, indices: &[usize]) -> bool {
    unsafe { indices.iter().any(|i| command == id(h, *i)) }
}
/// # Safety
/// Tab/window creation may trigger autocommands; alternate-buffer updates use live current state and validate the saved window.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_splitview(e: *mut Exarg, host: *const EditingHost) {
    unsafe {
        let h = &*host;
        let n = &*h.normal;
        let r = &*n.range;
        let l = &*n.lifecycle;
        let b = &*l.buffers;
        let nav = &*l.navigation;
        let alloc = (*(*r.lookup).arguments).allocation;
        let old = *r.window;
        let mut name = ptr::null_mut();
        let tab = matches_command((*e).cmdidx, h, &[15, 30, 14]);
        if crate::storage::buffer::bt_quickfix(*r.buffer) && *b.modifier_tab == 0 {
            if (*e).cmdidx == id(h, 20) {
                (*e).cmdidx = id(h, 13);
            }
            if (*e).cmdidx == id(h, 21) {
                (*e).cmdidx = id(h, 16);
            }
        }
        'split: {
            if matches_command((*e).cmdidx, h, &[31, 30]) {
                if *(h.find_option)() != 0 {
                    name = reovim_findfunc_file(
                        (*e).arg,
                        string_len((*e).arg),
                        if (*e).addr_count > 0 { (*e).line2 } else { 1 },
                        n.filename,
                    );
                } else {
                    let mut file = ptr::null_mut();
                    let mut search = ptr::null_mut();
                    name = (h.find_path)(
                        (*e).arg,
                        string_len((*e).arg),
                        id(h, 10),
                        1,
                        *field(*r.buffer, 4, h),
                        &mut file,
                        &mut search,
                    );
                    reovim_xfree(file.cast(), alloc);
                    (h.cleanup_search)(search);
                }
                if name.is_null() {
                    break 'split;
                }
                (*e).arg = name;
            }
            if tab {
                let after = if *b.modifier_tab != 0 {
                    *b.modifier_tab
                } else if (*e).addr_count == 0 {
                    0
                } else {
                    (*e).line2 + 1
                };
                if !(h.new_tab)(after, (*e).arg, true, ptr::null_mut()).is_null() {
                    reovim_do_exedit(e, old, h);
                    crate::autocmd::apply_autocmds(
                        id(h, 32),
                        ptr::null(),
                        ptr::null(),
                        false,
                        *r.buffer,
                    );
                    if *r.window != old
                        && (nav.valid_window)(old)
                        && *field::<*mut c_void>(old, 0, h) != *r.buffer
                        && *b.modifier_flags & id(h, 29) == 0
                    {
                        *field::<i32>(old, 7, h) = read(*r.buffer, 3, r);
                    }
                }
            } else if (h.split)(
                if (*e).addr_count > 0 { (*e).line2 } else { 0 },
                if *(*e).cmd == b'v' { id(h, 33) } else { 0 },
            ) != 0
            {
                if *(*e).arg != 0 {
                    *field::<i32>(*r.window, 8, h) = 0;
                    *field::<i32>(*r.window, 9, h) = 0;
                } else {
                    (h.scrollbind)(false);
                }
                reovim_do_exedit(e, old, h);
            }
        }
        reovim_xfree(name.cast(), alloc);
    }
}

crate::foundations::layout!(
    reovim_ex_editing_host_layout,
    EditingHost {
        normal,
        display,
        offsets,
        ids,
        exmode,
        pressed_return,
        no_reprint,
        message_row,
        command_row,
        lines_left,
        ex_getter,
        mode_changed,
        tick,
        flush_scroll,
        print,
        clear_message,
        error_text,
        write,
        close_tab,
        autocmd_window,
        can_set_buffer,
        find_option,
        find_path,
        cleanup_search,
        global_busy,
        message,
        pending_exmode,
        readonly,
        cmdline_ui,
        leave_cmdline,
        stuff,
        enter_normal,
        edit_buffer,
        text_or_buffer_locked,
        enter_cleanup,
        leave_cleanup,
        check_argument,
        new_tab,
        split,
        scrollbind
    }
);
