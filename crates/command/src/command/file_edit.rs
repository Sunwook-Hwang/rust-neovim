//! Buffer editing and reloading policy, including reentrant autocommand recovery.
use super::{
    buffer_commands::{BufferReference, reovim_cmd_check_changed, reovim_cmd_check_filename},
    commandline::reovim_do_cmdline,
    ex_cmds_retired::file_edit_native as native,
    operations::cursor,
    ranges::{Exarg, lines},
};
use crate::command::ex_docmd_retired::normal_native;
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::{reovim_aborting, reovim_should_abort},
    text::reovim_text_skipwhite,
    value::mbyte::Position,
};
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowRef, buf, tab, win};
/// Parse a signed ASCII decimal integer after skipping C whitespace (` `, `\t`, `\n`, `\r`, `\x0b`, `\x0c`).
pub(crate) fn parse_atol_bytes(bytes: &[u8]) -> i64 {
    let trimmed = bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .map_or(&b""[..], |i| &bytes[i..]);
    let (neg, rest) = match trimmed.first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    let mut acc = 0i64;
    for &b in rest {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
    }
    if neg { acc.wrapping_neg() } else { acc }
}
fn id(index: usize) -> i32 {
    native::id(index)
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
            WindowRef::from_raw_unchecked(*super::ranges::window()).field(win::SCROLLOFF);
        let global_so = *local_so < 0;
        let command = if e.is_null() {
            ptr::null_mut()
        } else {
            (*e).do_ecmd_cmd
        };
        let mut old = BufferReference::default();
        super::ex_cmds_retired::set_bufref((&raw mut old).cast(), *super::ranges::buffer());
        let mut reference = BufferReference::default();
        'edit: {
            let other = if number != 0 {
                if number
                    == reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *super::ranges::buffer(),
                    )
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
                    && BufferRef::from_raw_unchecked(*super::ranges::buffer())
                        .read(buf::FULL_NAME)
                        .is_null()
                {
                    false
                } else {
                    if *full == 0 {
                        let cur_ref = BufferRef::from_raw_unchecked(*super::ranges::buffer());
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
                && !BufferRef::from_raw_unchecked(*super::ranges::buffer())
                    .read(buf::TERMINAL)
                    .is_null()
            {
                crate::command::ex_docmd_retired::check_arg_idx(*super::ranges::window());
                crate::command::ex_docmd_retired::maketitle();
                result = 1;
                break 'edit;
            }
            if ((!other && flags & 4 == 0)
                || (BufferRef::from_raw_unchecked(*super::ranges::buffer()).read(buf::WINDOWS)
                    == 1
                    && flags & 0x31 == 0))
                && reovim_cmd_check_changed(
                    *super::ranges::buffer(),
                    if super::buffer_commands::autowrite_all() != 0 {
                        1
                    } else {
                        0
                    } | if other { 0 } else { 2 }
                        | if flags & 8 != 0 { 4 } else { 0 }
                        | if e.is_null() { 0 } else { 16 },
                )
            {
                if number == 0 && other && !full.is_null() {
                    super::ex_cmds_retired::setaltfname(full, short, new_line.max(0));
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
                let previous_alt =
                    WindowRef::from_raw_unchecked(*super::ranges::window()).read(win::ALT_FNUM);
                if flags & 0x30 == 0 {
                    if super::buffer_commands::modifier_flags() & id(0) == 0 {
                        WindowRef::from_raw_unchecked(*super::ranges::window()).write(
                            win::ALT_FNUM,
                            BufferRef::from_raw_unchecked(*super::ranges::buffer())
                                .read(buf::NUMBER),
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
                            (parse_atol_bytes(bytes) as i32).max(1)
                        };
                        let added = crate::value::window::frame::direct::buflist_new(
                            full,
                            short,
                            line,
                            id(1),
                        );
                        if !added.is_null() && flags & 0x20 != 0 {
                            WindowRef::from_raw_unchecked(*super::ranges::window()).write(
                                win::ALT_FNUM,
                                BufferRef::from_raw_unchecked(added).read(buf::NUMBER),
                            );
                        }
                        break 'edit;
                    }
                    let buffer = crate::value::window::frame::direct::buflist_new(
                        full,
                        short,
                        0,
                        id(2) | if flags & 2 != 0 { 0 } else { id(3) },
                    );
                    if !old_window.is_null() {
                        old_window = *super::ranges::window();
                    }
                    super::ex_cmds_retired::set_bufref(
                        (&mut old as *mut BufferReference).cast(),
                        *super::ranges::buffer(),
                    );
                    buffer
                };
                if buffer.is_null() {
                    break 'edit;
                }
                if BufferRef::from_raw_unchecked(buffer).read(buf::SPLIT_LOCK) != 0 {
                    let winbuf =
                        WindowRef::from_raw_unchecked(*super::ranges::window()).read(win::BUFFER);
                    if old_window.is_null() && !winbuf.is_null() {
                        let wb = BufferRef::from_raw_unchecked(winbuf);
                        let nwin = wb.read(buf::WINDOWS);
                        if nwin > 1 {
                            wb.write(buf::WINDOWS, nwin - 1);
                        }
                    }
                    crate::message::emsg(
                        c"E1546: Cannot switch to a closing buffer".as_ptr().cast(),
                    );
                    break 'edit;
                }
                if WindowRef::from_raw_unchecked(*super::ranges::window()).read(win::ALT_FNUM)
                    == BufferRef::from_raw_unchecked(buffer).read(buf::NUMBER)
                    && previous_alt != 0
                {
                    WindowRef::from_raw_unchecked(*super::ranges::window())
                        .write(win::ALT_FNUM, previous_alt);
                }
                old_buffer = !reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::MEMFILE)
                    .is_null();
                if old_buffer {
                    super::ex_cmds_retired::set_bufref((&raw mut reference).cast(), buffer);
                    super::ex_cmds_retired::reovim_buffer_check_timestamp(buffer);
                    if !super::ex_cmds_retired::bufref_valid((&raw mut reference).cast())
                        || *super::ranges::buffer() != old.buffer
                        || reovim_aborting()
                    {
                        break 'edit;
                    }
                }
                if (old_buffer && new_line == 0) || new_line == -1 {
                    let position = super::ex_cmds_retired::reovim_file_edit_last_position(buffer);
                    new_line = position.line;
                    saved_column = position.col;
                }
                if buffer != *super::ranges::buffer() {
                    assert!((*native::command_window_buffer()).is_null());
                    let saved_type = reovim_base::editor_globals::cmdwin_type();
                    let saved_win = *native::command_window();
                    let saved_old = *native::command_window_old();
                    reovim_base::editor_globals::set_cmdwin_type(0);
                    *native::command_window() = ptr::null_mut();
                    *native::command_window_old() = ptr::null_mut();
                    let fname = BufferRef::from_raw_unchecked(buffer).read(buf::FNAME);
                    let name = if fname.is_null() {
                        ptr::null_mut()
                    } else {
                        reovim_xstrdup(fname)
                    };
                    let saved_new = *native::new_autocmd_buffer();
                    super::ex_cmds_retired::set_bufref(native::new_autocmd_buffer().cast(), buffer);
                    crate::autocmd::apply_autocmds(
                        id(4),
                        ptr::null(),
                        ptr::null(),
                        false,
                        *super::ranges::buffer(),
                    );
                    reovim_base::editor_globals::set_cmdwin_type(saved_type);
                    *native::command_window() = saved_win;
                    *native::command_window_old() = saved_old;
                    if !super::ex_cmds_retired::bufref_valid(native::new_autocmd_buffer().cast()) {
                        super::ex_cmds_retired::delbuf_msg(name);
                        *native::new_autocmd_buffer() = saved_new;
                        break 'edit;
                    }
                    if reovim_aborting() {
                        reovim_xfree(name.cast());
                        *native::new_autocmd_buffer() = saved_new;
                        break 'edit;
                    }
                    if buffer == *super::ranges::buffer() {
                        auto_buffer = true;
                    } else {
                        let current_window = *super::ranges::window();
                        let was_buffer = *super::ranges::buffer();
                        WindowRef::from_raw_unchecked(current_window).write(win::LOCKED, true);
                        let buf_ref = BufferRef::from_raw_unchecked(buffer);
                        buf_ref.write(buf::LOCKED, buf_ref.read(buf::LOCKED) + 1);
                        if *super::ranges::buffer() == old.buffer {
                            super::ex_cmds_retired::buf_copy_options(buffer, id(5));
                        }
                        crate::storage::undo::reovim_undo_sync(false);
                        let terminal = BufferRef::from_raw_unchecked(*super::ranges::buffer())
                            .read(buf::TERMINAL);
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
                            old_window,
                            *super::ranges::buffer(),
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
                            && !WindowRef::from_raw_unchecked(*super::ranges::window())
                                .read(win::BUFFER)
                                .is_null()
                        {
                            reovim_xfree(name.cast());
                            *native::new_autocmd_buffer() = saved_new;
                            break 'edit;
                        }
                        if !super::ex_cmds_retired::bufref_valid(
                            native::new_autocmd_buffer().cast(),
                        ) {
                            super::ex_cmds_retired::delbuf_msg(name);
                            *native::new_autocmd_buffer() = saved_new;
                            break 'edit;
                        }
                        if buffer == *super::ranges::buffer() {
                            if decremented && super::ex_cmds_retired::buf_valid(was_buffer) {
                                let wb = BufferRef::from_raw_unchecked(was_buffer);
                                wb.write(buf::WINDOWS, wb.read(buf::WINDOWS) + 1);
                            }
                            if super::ex_cmds_retired::win_valid_any_tab(old_window)
                                && WindowRef::from_raw_unchecked(old_window)
                                    .read(win::BUFFER)
                                    .is_null()
                            {
                                WindowRef::from_raw_unchecked(old_window)
                                    .write(win::BUFFER, was_buffer);
                            }
                            auto_buffer = true;
                        } else {
                            let cur_win = WindowRef::from_raw_unchecked(*super::ranges::window());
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
                            cur_win.write(win::BUFFER, buffer);
                            *super::ranges::buffer() = buffer;
                            let buf_ref = BufferRef::from_raw_unchecked(buffer);
                            buf_ref.write(buf::WINDOWS, buf_ref.read(buf::WINDOWS) + 1);
                            if !old_buffer && !e.is_null() {
                                super::ex_cmds_retired::set_file_options(true, e);
                                super::ex_cmds_retired::set_forced_fenc(e);
                            }
                        }
                        super::ex_cmds_retired::get_winopts(*super::ranges::buffer());
                        got_options = true;
                    }
                    reovim_xfree(name.cast());
                    *native::new_autocmd_buffer() = saved_new;
                }
                let mark =
                    WindowRef::from_raw_unchecked(*super::ranges::window()).field(win::PCMARK);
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
            let buffer = *super::ranges::buffer();
            if flags & 2 != 0 || reovim_base::editor_globals::keep_help_flag() {
                super::ex_cmds_retired::prepare_help_buffer();
            } else if !super::ex_cmds_retired::bt_help(*super::ranges::buffer()) {
                crate::value::window::frame::direct::set_buflisted(1);
            }
            if buffer != *super::ranges::buffer() || reovim_aborting() {
                break 'edit;
            }
            BufferRef::from_raw_unchecked(*super::ranges::buffer()).write(buf::DID_FILETYPE, false);
            if !other && !old_buffer {
                crate::upcalls_l5_edit::reovim_upcall_l5e_m_set_last_cursor(
                    *super::ranges::window(),
                );
                if new_line == -1 || new_line == 0 {
                    let position = cursor();
                    new_line = (*position).line;
                    saved_column = (*position).col;
                }
                let buffer = *super::ranges::buffer();
                let fname = BufferRef::from_raw_unchecked(buffer).read(buf::FNAME);
                let name = if fname.is_null() {
                    ptr::null_mut()
                } else {
                    reovim_xstrdup(fname)
                };
                super::ex_cmds_retired::set_bufref((&raw mut reference).cast(), buffer);
                if BufferRef::from_raw_unchecked(*super::ranges::buffer()).read(buf::FLAGS) & 4 == 0
                    && (native::undo_reload() < 0 || lines() as i64 <= native::undo_reload())
                {
                    crate::storage::undo::reovim_undo_sync(false);
                    if crate::storage::undo::save::reovim_undo_save_common(
                        *super::ranges::buffer(),
                        0,
                        lines() + 1,
                        0,
                        true,
                    ) == 0
                    {
                        reovim_xfree(name.cast());
                        break 'edit;
                    }
                    crate::storage::undo::reovim_undo_unchanged(*super::ranges::buffer());
                    super::ex_cmds_retired::buf_freeall(*super::ranges::buffer(), id(7));
                    read_flags = id(8);
                } else {
                    super::ex_cmds_retired::buf_freeall(*super::ranges::buffer(), 0);
                }
                if !super::ex_cmds_retired::bufref_valid((&raw mut reference).cast()) {
                    super::ex_cmds_retired::delbuf_msg(name);
                    break 'edit;
                }
                reovim_xfree(name.cast());
                if buffer != *super::ranges::buffer() || reovim_aborting() {
                    break 'edit;
                }
                super::ex_cmds_retired::buf_clear_file(*super::ranges::buffer());
                let cur_buf = BufferRef::from_raw_unchecked(*super::ranges::buffer());
                (*cur_buf.field(buf::OP_START)).line = 0;
                (*cur_buf.field(buf::OP_END)).line = 0;
            }
            result = 1;
            if !other {
                let cur_buf = BufferRef::from_raw_unchecked(*super::ranges::buffer());
                cur_buf.write(buf::FLAGS, cur_buf.read(buf::FLAGS) & !8);
            }
            crate::command::ex_docmd_retired::check_arg_idx(*super::ranges::window());
            if !auto_buffer {
                super::ex_cmds_retired::curwin_init();
                let mut tab = *super::ranges::first_tab();
                while !tab.is_null() {
                    let mut window = if tab == *super::ranges::tab() {
                        *super::ranges::first_window()
                    } else {
                        TabpageRef::from_raw_unchecked(tab).read(tab::FIRST)
                    };
                    while !window.is_null() {
                        let win_ref = WindowRef::from_raw_unchecked(window);
                        if win_ref.read(win::BUFFER) == *super::ranges::buffer() {
                            super::ex_cmds_retired::foldUpdateAll(window);
                        }
                        window = win_ref.read(win::NEXT);
                    }
                    tab = TabpageRef::from_raw_unchecked(tab).read(tab::NEXT);
                }
                crate::value::window::frame::direct::do_autochdir();
                let position = *cursor();
                topline =
                    WindowRef::from_raw_unchecked(*super::ranges::window()).read(win::TOPLINE);
                if !old_buffer {
                    reovim_base::editor_globals::set_swap_exists_action(id(9));
                    let cur_buf = BufferRef::from_raw_unchecked(*super::ranges::buffer());
                    cur_buf.write(buf::FLAGS, cur_buf.read(buf::FLAGS) | 2);
                    if flags & 0x40 != 0 {
                        read_flags |= id(10);
                    }
                    if reovim_should_abort(crate::value::window::frame::direct::open_buffer(
                        false,
                        e.cast(),
                        read_flags,
                    )) {
                        result = 0;
                    }
                    if reovim_base::editor_globals::swap_exists_action() == id(11) {
                        result = 0;
                    }
                    crate::value::window::frame::direct::handle_swap_exists((&raw mut old).cast());
                } else {
                    crate::value::window::frame::direct::do_modelines(id(12));
                    super::ex_cmds_retired::reovim_file_edit_autocmd_retval(
                        id(13),
                        *super::ranges::buffer(),
                        &mut result,
                    );
                    if flags & 0x40 == 0 {
                        super::ex_cmds_retired::reovim_file_edit_autocmd_retval(
                            id(14),
                            *super::ranges::buffer(),
                            &mut result,
                        );
                    }
                }
                crate::command::ex_docmd_retired::check_arg_idx(*super::ranges::window());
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
                if WindowRef::from_raw_unchecked(*super::ranges::window()).read(win::TOPLINE)
                    == topline
                {
                    topline = 0;
                }
                super::ex_cmds_retired::changed_line_abv_curs();
                crate::command::ex_docmd_retired::maketitle();
            }
            if WindowRef::from_raw_unchecked(*super::ranges::window()).read(win::DIFF) != 0 {
                super::ex_cmds_retired::diff_buf_add(*super::ranges::buffer());
                super::ex_cmds_retired::diff_invalidate(*super::ranges::buffer());
            }
            if got_options
                && WindowRef::from_raw_unchecked(*super::ranges::window()).read(win::SPELL) != 0
                && *crate::spell::retired::window_spelllang(*super::ranges::window()) != 0
            {
                super::ex_cmds_retired::parse_spelllang(*super::ranges::window());
            }
            if command.is_null() {
                if new_column >= 0 {
                    let position = cursor();
                    (*position).line = new_line;
                    (*position).col = new_column;
                    super::display::check_cursor(*super::ranges::window());
                } else if new_line > 0 {
                    (*cursor()).line = new_line;
                    super::ex_cmds_retired::check_cursor_lnum(*super::ranges::window());
                    if saved_column >= 0 && native::startofline() == 0 {
                        (*cursor()).col = saved_column;
                        super::ex_cmds_retired::check_cursor_col(*super::ranges::window());
                        (*cursor()).extra = 0;
                        WindowRef::from_raw_unchecked(*super::ranges::window())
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
                if super::ex_cmds_retired::shortmess(id(17))
                    && reovim_base::editor_globals::msg_listdo_overwrite() == 0
                    && !reovim_base::editor_globals::exiting()
                    && crate::ex_eval::retired::life::verbose() == 0
                {
                    reovim_base::editor_globals::set_msg_scroll(0);
                }
                if reovim_base::editor_globals::msg_scroll() == 0 {
                    crate::message::reovim_msg_check_for_delay(false);
                }
                crate::message::reovim_msg_start();
                reovim_base::editor_globals::set_msg_scroll(saved);
                reovim_base::editor_globals::set_msg_scrolled_ign(true);
                if !super::ex_cmds_retired::shortmess(id(18)) {
                    super::ex_cmds_retired::fileinfo_unwind(0, 1, false);
                }
                reovim_base::editor_globals::set_msg_scrolled_ign(false);
            }
            BufferRef::from_raw_unchecked(*super::ranges::buffer())
                .write(buf::LAST_USED, crate::os_time::reovim_os_time() as i64);
            if !command.is_null() {
                reovim_do_cmdline(command, None, ptr::null_mut(), 1);
            }
            if BufferRef::from_raw_unchecked(*super::ranges::buffer()).read(buf::KEYMAP_STATE) & 1
                != 0
            {
                super::ex_cmds_retired::keymap_init();
            }
            reovim_base::editor_globals::adjust_redrawing_disabled(-1);
            redraw_inc = false;
            if !reovim_base::editor_globals::skip_redraw() {
                let saved = if global_so {
                    native::scrolloff()
                } else {
                    *local_so
                };
                if topline == 0 && command.is_null() {
                    if global_so {
                        native::set_scrolloff(999);
                    } else {
                        *local_so = 999;
                    }
                }
                super::ex_docmd_retired::update_topline(*super::ranges::window());
                let cur_win = WindowRef::from_raw_unchecked(*super::ranges::window());
                let cur_topline = cur_win.read(win::TOPLINE);
                cur_win.write(
                    win::SCROLLBIND_POS,
                    super::ex_cmds_retired::plines_m_win_fill(
                        *super::ranges::window(),
                        1,
                        cur_topline,
                    ),
                );
                if global_so {
                    native::set_scrolloff(saved);
                } else {
                    *local_so = saved;
                }
                super::ex_docmd_retired::redraw_curbuf_later(id(19));
            }
            crate::value::window::frame::direct::do_autochdir();
        }
        if super::ex_cmds_retired::bufref_valid((&mut old as *mut BufferReference).cast()) {
            let old_term = BufferRef::from_raw_unchecked(old.buffer).read(buf::TERMINAL);
            if !old_term.is_null() {
                super::ex_cmds_retired::terminal_check_size(old_term);
            }
        }
        if !super::ex_cmds_retired::bufref_valid((&mut old as *mut BufferReference).cast())
            || *super::ranges::buffer() != old.buffer
        {
            let cur_term =
                BufferRef::from_raw_unchecked(*super::ranges::buffer()).read(buf::TERMINAL);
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

#[cfg(test)]
mod tests {
    use super::parse_atol_bytes;

    #[test]
    fn parse_atol_bytes_handles_whitespace_signs_and_suffixes() {
        assert_eq!(parse_atol_bytes(b""), 0);
        assert_eq!(parse_atol_bytes(b"   \t\n\r\x0b\x0c42abc"), 42);
        assert_eq!(parse_atol_bytes(b"+17"), 17);
        assert_eq!(parse_atol_bytes(b" -99 "), -99);
        assert_eq!(parse_atol_bytes(b"abc"), 0);
        assert_eq!(parse_atol_bytes(b"-"), 0);
        assert_eq!(parse_atol_bytes(b"0"), 0);
    }
}
