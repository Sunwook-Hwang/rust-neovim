//! Buffer editing and reloading policy, including reentrant autocommand recovery.
use super::{
    buffer_commands::{reovim_cmd_check_changed, reovim_cmd_check_filename},
    commandline::run_lines,
    ex_cmds_retired::file_edit_native as native,
    operations::cursor,
    ranges::{Exarg, lines},
};
use crate::command::ex_docmd_retired::normal_native;
use crate::{
    allocation::reovim_xfree,
    ex_eval::{reovim_aborting, reovim_should_abort},
    text::reovim_text_skipwhite,
    value::mbyte::Position,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::buffer_store::{self, BufferNumber};
use reovim_base::typed_refs::LiveBuffer;
use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};
use std::ffi::CString;
fn id(index: usize) -> i32 {
    native::id(index)
}
/// The name of `buffer`, kept for the message that an autocommand deleted it.
fn buffer_name(buffer: LiveBuffer<'_>) -> CString {
    CString::new(buffer.read_cstr_bytes(buf::FNAME)).unwrap_or_default()
}

/// Starts an empty buffer in the current window. `flags`: the `ECMD_` ones.
pub(super) fn edit_new_buffer(flags: i32) {
    let none = ptr::null_mut();
    // SAFETY: there is no name, no command and no old window; this runs on the editor main thread.
    unsafe { reovim_do_ecmd(0, none, none, ptr::null_mut(), 0, flags, ptr::null_mut()) };
}

/// # Safety
/// Native buffer references are refreshed across autocmds. Offsets and signed option fields follow Native ABI; scrolloff retains the original option pointer throughout reentry.
pub unsafe fn reovim_do_ecmd(
    number: i32,
    mut full: *mut u8,
    mut short: *mut u8,
    e: *mut Exarg,
    mut new_line: i32,
    flags: i32,
    mut old_window: *mut c_void,
) -> i32 {
    unsafe {
        let mut auto_buffer = false;
        let mut swap_command = false;
        let mut free_name = ptr::null_mut();
        let mut result = 0;
        let mut topline = 0;
        let mut new_column = -1;
        let mut saved_column = -1;
        let mut got_options = false;
        let mut read_flags = 0;
        let mut redraw_inc = false;
        let local_so =
            WindowRef::from_raw_unchecked(super::ranges::cur_window()).field(win::SCROLLOFF);
        let global_so = *local_so < 0;
        let command = if e.is_null() {
            ptr::null_mut()
        } else {
            (*e).do_ecmd_cmd
        };
        let mut old = BufferNumber::of(crate::command::ranges::live_buffer());
        'edit: {
            let other = if number != 0 {
                if number
                    == crate::command::ranges::live_buffer()
                        .read(reovim_state::typed_refs::buf::NUMBER)
                {
                    return 1;
                }
                true
            } else {
                if short.is_null() {
                    short = full;
                }
                if native::INSENSITIVE && !short.is_null() {
                    super::ex_cmds_retired::reovim_file_edit_case(short);
                }
                if flags & 0x30 != 0 && (full.is_null() || *full == 0) {
                    break 'edit;
                }
                if full.is_null() {
                    true
                } else if *full == 0
                    && crate::command::ranges::live_buffer()
                        .read(buf::FULL_NAME)
                        .is_null()
                {
                    false
                } else {
                    if *full == 0 {
                        let cur_ref = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
                        full = cur_ref.read(buf::FULL_NAME);
                        short = cur_ref.read(buf::FNAME);
                    }
                    free_name = super::ex_cmds_retired::fix_fname(full);
                    if !free_name.is_null() {
                        full = free_name;
                    }
                    super::ex_docmd_retired::otherfile(full)
                }
            };
            if !other
                && !crate::command::ranges::live_buffer()
                    .read(buf::TERMINAL)
                    .is_null()
            {
                crate::command::ex_docmd_retired::check_arg_idx(super::ranges::live_window());
                crate::command::ex_docmd_retired::maketitle();
                result = 1;
                break 'edit;
            }
            if ((!other && flags & 4 == 0)
                || (crate::command::ranges::live_buffer().read(buf::WINDOWS) == 1
                    && flags & 0x31 == 0))
                && reovim_cmd_check_changed(
                    super::ranges::cur_buffer(),
                    if reovim_base::option_values::AUTOWRITEALL.get() {
                        1
                    } else {
                        0
                    } | if other { 0 } else { 2 }
                        | if flags & 8 != 0 { 4 } else { 0 }
                        | if e.is_null() { 0 } else { 16 },
                )
            {
                if number == 0 && other && !full.is_null() {
                    super::ex_cmds_retired::setaltfname(
                        (!full.is_null()).then(|| core::ffi::CStr::from_ptr(full.cast())),
                        (!short.is_null()).then(|| core::ffi::CStr::from_ptr(short.cast())),
                        new_line.max(0),
                    );
                }
                break 'edit;
            }
            super::ex_cmds_retired::reset_VIsual();
            if !old_window.is_null() && !crate::value::window::control::win_valid(old_window) {
                old_window = ptr::null_mut();
            }
            swap_command = super::ex_cmds_retired::retired_set_swapcommand(command, new_line);
            let old_buffer;
            if other {
                let previous_alt = crate::command::ranges::live_window().read(win::ALT_FNUM);
                if flags & 0x30 == 0 {
                    if super::buffer_commands::modifier_flags() & id(0) == 0 {
                        WindowRef::from_raw_unchecked(super::ranges::cur_window()).write(
                            win::ALT_FNUM,
                            crate::command::ranges::live_buffer().read(buf::NUMBER),
                        );
                    }
                    if !old_window.is_null() {
                        super::ex_cmds_retired::buflist_altfpos(old_window);
                    }
                }
                let buffer = if number != 0 {
                    super::ex_cmds_retired::buflist_findnr(number)
                } else {
                    if flags & 0x30 != 0 {
                        let line = if command.is_null() {
                            0
                        } else {
                            let bytes = core::ffi::CStr::from_ptr(command.cast()).to_bytes();
                            (reovim_base::text::atol(bytes) as i32).max(1)
                        };
                        let added = crate::value::window::frame::direct::buflist_new(
                            (!full.is_null()).then(|| core::ffi::CStr::from_ptr(full.cast())),
                            (!short.is_null()).then(|| core::ffi::CStr::from_ptr(short.cast())),
                            line,
                            id(1),
                        );
                        if let Some(added) = added
                            && flags & 0x20 != 0
                        {
                            WindowRef::from_raw_unchecked(super::ranges::cur_window())
                                .write(win::ALT_FNUM, added.as_ref().number());
                        }
                        break 'edit;
                    }
                    let buffer = crate::value::window::frame::direct::buflist_new(
                        (!full.is_null()).then(|| core::ffi::CStr::from_ptr(full.cast())),
                        (!short.is_null()).then(|| core::ffi::CStr::from_ptr(short.cast())),
                        0,
                        id(2) | if flags & 2 != 0 { 0 } else { id(3) },
                    )
                    .map_or(ptr::null_mut(), |b| b.as_ptr());
                    if !old_window.is_null() {
                        old_window = super::ranges::cur_window();
                    }
                    old = BufferNumber::of(crate::command::ranges::live_buffer());
                    buffer
                };
                if buffer.is_null() {
                    break 'edit;
                }
                if BufferRef::from_raw_unchecked(buffer).read(buf::SPLIT_LOCK) != 0 {
                    let winbuf = crate::command::ranges::live_window().read(win::BUFFER);
                    if old_window.is_null() && !winbuf.is_null() {
                        let wb = BufferRef::from_raw_unchecked(winbuf);
                        let nwin = wb.read(buf::WINDOWS);
                        if nwin > 1 {
                            wb.write(buf::WINDOWS, nwin - 1);
                        }
                    }
                    crate::message::emsg_cstr(c"E1546: Cannot switch to a closing buffer");
                    break 'edit;
                }
                if crate::command::ranges::live_window().read(win::ALT_FNUM)
                    == BufferRef::from_raw_unchecked(buffer).read(buf::NUMBER)
                    && previous_alt != 0
                {
                    WindowRef::from_raw_unchecked(super::ranges::cur_window())
                        .write(win::ALT_FNUM, previous_alt);
                }
                old_buffer = !reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::MEMFILE)
                    .is_null();
                if old_buffer {
                    let held = BufferNumber::of_opt(LiveBuffer::from_raw(buffer));
                    super::ex_cmds_retired::reovim_buffer_check_timestamp(buffer);
                    if !held.is_live()
                        || !old.names(Some(crate::command::ranges::live_buffer()))
                        || reovim_aborting()
                    {
                        break 'edit;
                    }
                }
                if (old_buffer && new_line == 0) || new_line == -1 {
                    let position = *crate::storage::buffer_retired::buflist_findfmark_live(
                        reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                    )
                    .as_ptr()
                    .cast::<Position>();
                    new_line = position.line;
                    saved_column = position.col;
                }
                if buffer != super::ranges::cur_buffer() {
                    assert!((*native::command_window_buffer()).is_null());
                    let saved_type = reovim_base::editor_globals::cmdwin_type();
                    let saved_win = *native::command_window();
                    let saved_old = *native::command_window_old();
                    reovim_base::editor_globals::set_cmdwin_type(0);
                    *native::command_window() = ptr::null_mut();
                    *native::command_window_old() = ptr::null_mut();
                    let name = buffer_name(BufferRef::from_raw_unchecked(buffer).as_live());
                    let entering = BufferNumber::of_opt(LiveBuffer::from_raw(buffer));
                    let saved_new = buffer_store::set_entering(entering);
                    crate::autocmd::fire(crate::autocmd::AutoEvent::current(id(4)));
                    reovim_base::editor_globals::set_cmdwin_type(saved_type);
                    *native::command_window() = saved_win;
                    *native::command_window_old() = saved_old;
                    if !buffer_store::entering().is_live() {
                        super::ex_cmds_retired::delbuf_msg(&name);
                        buffer_store::set_entering(saved_new);
                        break 'edit;
                    }
                    if reovim_aborting() {
                        buffer_store::set_entering(saved_new);
                        break 'edit;
                    }
                    if buffer == super::ranges::cur_buffer() {
                        auto_buffer = true;
                    } else {
                        let current_window = super::ranges::cur_window();
                        let was_buffer = super::ranges::cur_buffer();
                        WindowRef::from_raw_unchecked(current_window).write(win::LOCKED, true);
                        let buf_ref = BufferRef::from_raw_unchecked(buffer);
                        buf_ref.write(buf::LOCKED, buf_ref.read(buf::LOCKED) + 1);
                        if old.names(Some(crate::command::ranges::live_buffer())) {
                            super::ex_cmds_retired::buf_copy_options(buffer, id(5));
                        }
                        crate::storage::undo::reovim_undo_sync(false);
                        let terminal = crate::command::ranges::live_buffer().read(buf::TERMINAL);
                        let action = if flags & 1 != 0
                            || (!terminal.is_null()
                                && crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_running(
                                    terminal.cast(),
                                )) {
                            0
                        } else {
                            id(6)
                        };
                        let decremented = super::ex_cmds_retired::close_buffer(
                            reovim_base::typed_refs::LiveWindow::from_raw(old_window),
                            crate::value::window::host::curbuf_live_mut(),
                            action,
                            false,
                            false,
                        );
                        if crate::value::window::control::win_valid(current_window) {
                            WindowRef::from_raw_unchecked(current_window).write(win::LOCKED, false);
                        }
                        let buf_ref = BufferRef::from_raw_unchecked(buffer);
                        buf_ref.write(buf::LOCKED, buf_ref.read(buf::LOCKED) - 1);
                        if reovim_aborting()
                            && !crate::command::ranges::live_window()
                                .read(win::BUFFER)
                                .is_null()
                        {
                            buffer_store::set_entering(saved_new);
                            break 'edit;
                        }
                        if !buffer_store::entering().is_live() {
                            super::ex_cmds_retired::delbuf_msg(&name);
                            buffer_store::set_entering(saved_new);
                            break 'edit;
                        }
                        if buffer == super::ranges::cur_buffer() {
                            if decremented && super::ex_cmds_retired::buf_valid(was_buffer) {
                                let wb = BufferRef::from_raw_unchecked(was_buffer);
                                wb.write(buf::WINDOWS, wb.read(buf::WINDOWS) + 1);
                            }
                            if super::ex_cmds_retired::win_valid_any_tab(old_window)
                                && WindowRef::from_raw_unchecked(old_window)
                                    .read(win::BUFFER)
                                    .is_null()
                            {
                                // nvim keeps the address of a buffer that was wiped out here.
                                let was = BufferRef::from_raw(was_buffer)
                                    .filter(|_| super::ex_cmds_retired::buf_valid(was_buffer));
                                WindowRef::from_raw_unchecked(old_window)
                                    .as_live_mut()
                                    .set_buffer(was);
                            }
                            auto_buffer = true;
                        } else {
                            let cur_win =
                                WindowRef::from_raw_unchecked(super::ranges::cur_window());
                            let window_buffer = cur_win.read(win::BUFFER);
                            if window_buffer.is_null()
                                || cur_win.read(win::SYNTAX)
                                    == BufferRef::from_raw_unchecked(window_buffer)
                                        .field(buf::SYNBLOCK)
                            {
                                cur_win.write(
                                    win::SYNTAX,
                                    BufferRef::from_raw_unchecked(buffer).field(buf::SYNBLOCK),
                                );
                            }
                            cur_win
                                .as_live_mut()
                                .set_buffer(BufferRef::from_raw(buffer));
                            reovim_base::live_state::set_current_buffer(
                                reovim_base::typed_refs::LiveBuffer::from_raw(buffer),
                            );
                            let buf_ref = BufferRef::from_raw_unchecked(buffer);
                            buf_ref.write(buf::WINDOWS, buf_ref.read(buf::WINDOWS) + 1);
                            if !old_buffer && let Some(command) = e.as_ref() {
                                super::ex_cmds_retired::set_file_options(true, Some(command));
                                super::ex_cmds_retired::set_forced_fenc(command);
                            }
                        }
                        super::ex_cmds_retired::get_winopts(
                            crate::value::window::host::curbuf_live(),
                        );
                        got_options = true;
                    }
                    buffer_store::set_entering(saved_new);
                }
                let mark =
                    WindowRef::from_raw_unchecked(super::ranges::cur_window()).field(win::PCMARK);
                (*mark).line = 1;
                (*mark).col = 0;
            } else {
                if flags & 0x30 != 0 || reovim_cmd_check_filename() == 0 {
                    break 'edit;
                }
                old_buffer = flags & 4 != 0;
            }
            reovim_base::editor_globals::adjust_redrawing_disabled(1);
            redraw_inc = true;
            let buffer = super::ranges::cur_buffer();
            if flags & 2 != 0 || reovim_base::editor_globals::keep_help_flag() {
                super::help::prepare_help_buffer();
            } else if !super::ranges::live_buffer().is_help() {
                crate::value::window::frame::direct::set_buflisted(1);
            }
            if buffer != super::ranges::cur_buffer() || reovim_aborting() {
                break 'edit;
            }
            BufferRef::from_raw_unchecked(super::ranges::cur_buffer())
                .write(buf::DID_FILETYPE, false);
            if !other && !old_buffer {
                crate::upcalls_l5_edit::reovim_upcall_l5e_m_set_last_cursor(
                    super::ranges::live_window(),
                );
                if new_line == -1 || new_line == 0 {
                    let position = cursor();
                    new_line = (*position).line;
                    saved_column = (*position).col;
                }
                let buffer = super::ranges::cur_buffer();
                let name = buffer_name(crate::command::ranges::live_buffer());
                let held = BufferNumber::of_opt(LiveBuffer::from_raw(buffer));
                if crate::command::ranges::live_buffer().read(buf::FLAGS) & 4 == 0
                    && (reovim_base::option_values::UNDORELOAD.get() < 0
                        || lines() as i64 <= reovim_base::option_values::UNDORELOAD.get())
                {
                    crate::storage::undo::reovim_undo_sync(false);
                    if crate::storage::undo::save::reovim_undo_save_common(
                        super::ranges::cur_buffer(),
                        0,
                        lines() + 1,
                        0,
                        true,
                    ) == 0
                    {
                        break 'edit;
                    }
                    crate::storage::undo::reovim_undo_unchanged(
                        &mut crate::value::window::host::curbuf_live_mut().expect("live curbuf"),
                    );
                    super::ex_cmds_retired::buf_freeall(
                        crate::value::window::host::curbuf_live_mut(),
                        id(7),
                    );
                    read_flags = id(8);
                } else {
                    super::ex_cmds_retired::buf_freeall(
                        crate::value::window::host::curbuf_live_mut(),
                        0,
                    );
                }
                if !held.is_live() {
                    super::ex_cmds_retired::delbuf_msg(&name);
                    break 'edit;
                }
                if buffer != super::ranges::cur_buffer() || reovim_aborting() {
                    break 'edit;
                }
                super::ex_cmds_retired::buf_clear_file(
                    crate::value::window::host::curbuf_live_mut(),
                );
                let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
                (*cur_buf.field(buf::OP_START)).line = 0;
                (*cur_buf.field(buf::OP_END)).line = 0;
            }
            result = 1;
            if !other {
                let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
                cur_buf.write(buf::FLAGS, cur_buf.read(buf::FLAGS) & !8);
            }
            crate::command::ex_docmd_retired::check_arg_idx(super::ranges::live_window());
            if !auto_buffer {
                super::ex_cmds_retired::curwin_init();
                for window in crate::command::ranges::live_buffer().windows() {
                    super::ex_cmds_retired::foldUpdateAll(window.as_ptr());
                }
                crate::value::window::frame::direct::do_autochdir();
                let position = *cursor();
                topline = crate::command::ranges::live_window().read(win::TOPLINE);
                if !old_buffer {
                    reovim_base::editor_globals::set_swap_exists_action(id(9));
                    let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
                    cur_buf.write(buf::FLAGS, cur_buf.read(buf::FLAGS) | 2);
                    if flags & 0x40 != 0 {
                        read_flags |= id(10);
                    }
                    if reovim_should_abort(crate::value::window::frame::direct::open_buffer(
                        false,
                        e.cast::<crate::value::abi_types::Exarg>().as_ref(),
                        read_flags,
                    )) {
                        result = 0;
                    }
                    if reovim_base::editor_globals::swap_exists_action() == id(11) {
                        result = 0;
                    }
                    crate::value::window::frame::direct::handle_swap_exists(old);
                } else {
                    crate::value::window::frame::direct::do_modelines(id(12));
                    crate::autocmd::fire_status(
                        crate::autocmd::AutoEvent::current(id(13)),
                        &mut result,
                    );
                    if flags & 0x40 == 0 {
                        crate::autocmd::fire_status(
                            crate::autocmd::AutoEvent::current(id(14)),
                            &mut result,
                        );
                    }
                }
                crate::command::ex_docmd_retired::check_arg_idx(super::ranges::live_window());
                let current = *cursor();
                if current.line != position.line
                    || current.col != position.col
                    || current.extra != position.extra
                {
                    let text = super::ex_cmds_retired::get_cursor_line_ptr();
                    if current.line != position.line
                        || current.col != reovim_text_skipwhite(text).offset_from(text) as i32
                    {
                        new_line = current.line;
                        new_column = current.col;
                    }
                }
                if crate::command::ranges::live_window().read(win::TOPLINE) == topline {
                    topline = 0;
                }
                super::ex_cmds_retired::changed_line_abv_curs();
                crate::command::ex_docmd_retired::maketitle();
            }
            if crate::command::ranges::live_window().read(win::DIFF) != 0 {
                super::ex_cmds_retired::diff_buf_add(
                    crate::value::window::host::curbuf_live().expect("live curbuf"),
                );
                super::ex_cmds_retired::diff_invalidate(super::ranges::cur_buffer());
            }
            if got_options
                && crate::command::ranges::live_window().read(win::SPELL) != 0
                && *crate::spell::retired::window_spelllang(super::ranges::cur_window()) != 0
            {
                super::ex_cmds_retired::parse_spelllang(super::ranges::cur_window());
            }
            if command.is_null() {
                if new_column >= 0 {
                    let position = cursor();
                    (*position).line = new_line;
                    (*position).col = new_column;
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
                        super::ranges::live_window(),
                    );
                } else if new_line > 0 {
                    (*cursor()).line = new_line;
                    super::ex_cmds_retired::check_cursor_lnum(super::ranges::live_window());
                    if saved_column >= 0 && !reovim_base::option_values::STARTOFLINE.get() {
                        (*cursor()).col = saved_column;
                        super::ex_cmds_retired::check_cursor_col(super::ranges::live_window());
                        (*cursor()).extra = 0;
                        WindowRef::from_raw_unchecked(super::ranges::cur_window())
                            .write(win::SET_CURSWANT, 1);
                    } else {
                        crate::command::ex_docmd_retired::beginline(id(15));
                    }
                } else {
                    if reovim_base::editor_globals::exmode_active() {
                        (*cursor()).line = lines();
                    }
                    crate::command::ex_docmd_retired::beginline(id(16));
                }
            }
            super::ex_cmds_retired::check_lnums(false);
            if old_buffer && !auto_buffer {
                let saved = reovim_base::editor_globals::msg_scroll();
                if reovim_base::option_values::shortmess(b'O')
                    && reovim_base::editor_globals::msg_listdo_overwrite() == 0
                    && !reovim_base::editor_globals::exiting()
                    && reovim_base::option_values::VERBOSE.get() == 0
                {
                    reovim_base::editor_globals::set_msg_scroll(0);
                }
                if reovim_base::editor_globals::msg_scroll() == 0 {
                    crate::message::reovim_msg_check_for_delay(false);
                }
                crate::message::reovim_msg_start();
                reovim_base::editor_globals::set_msg_scroll(saved);
                reovim_base::editor_globals::set_msg_scrolled_ign(true);
                if !reovim_base::option_values::shortmess(b'F') {
                    super::ex_cmds_retired::fileinfo_unwind(0, 1, false);
                }
                reovim_base::editor_globals::set_msg_scrolled_ign(false);
            }
            BufferRef::from_raw_unchecked(super::ranges::cur_buffer())
                .write(buf::LAST_USED, crate::os_time::reovim_os_time() as i64);
            if !command.is_null() {
                run_lines(Some(CStr::from_ptr(command.cast())), None, 1);
            }
            if crate::command::ranges::live_buffer().read(buf::KEYMAP_STATE) & 1 != 0 {
                super::ex_cmds_retired::keymap_init();
            }
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            redraw_inc = false;
            if !reovim_base::editor_globals::skip_redraw() {
                let saved = if global_so {
                    reovim_base::option_values::SCROLLOFF.get()
                } else {
                    *local_so
                };
                if topline == 0 && command.is_null() {
                    if global_so {
                        reovim_base::option_values::SCROLLOFF.set(999);
                    } else {
                        *local_so = 999;
                    }
                }
                super::ex_docmd_retired::update_topline(super::ranges::live_window());
                let cur_win = WindowRef::from_raw_unchecked(super::ranges::cur_window());
                let cur_topline = cur_win.read(win::TOPLINE);
                cur_win.write(
                    win::SCROLLBIND_POS,
                    super::ex_cmds_retired::plines_m_win_fill(
                        super::ranges::live_window(),
                        1,
                        cur_topline,
                    ),
                );
                if global_so {
                    reovim_base::option_values::SCROLLOFF.set(saved);
                } else {
                    *local_so = saved;
                }
                super::ex_docmd_retired::redraw_curbuf_later(id(19));
            }
            crate::value::window::frame::direct::do_autochdir();
        }
        if let Some(old) = old.get() {
            let old_term = old.read(buf::TERMINAL);
            if !old_term.is_null() {
                super::ex_cmds_retired::terminal_check_size(old_term);
            }
        }
        if !old.names(Some(crate::command::ranges::live_buffer())) {
            let cur_term = crate::command::ranges::live_buffer().read(buf::TERMINAL);
            if !cur_term.is_null() {
                super::ex_cmds_retired::terminal_check_size(cur_term);
            }
        }
        if redraw_inc {
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
        }
        if swap_command {
            super::ex_cmds_retired::set_vim_var_string(id(20), ptr::null(), -1);
        }
        reovim_xfree(free_name.cast());
        result
    }
}

pub(crate) use self::reovim_do_ecmd as do_ecmd;
