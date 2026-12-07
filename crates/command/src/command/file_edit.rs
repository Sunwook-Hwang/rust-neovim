//! Buffer editing and reloading policy, including reentrant autocommand recovery.
use super::{
    buffer_commands::{BufferReference, reovim_cmd_check_changed, reovim_cmd_check_filename},
    commandline::reovim_do_cmdline,
    ex_cmds_retired::file_edit_native as native,
    operations::cursor,
    ranges::{Exarg, lines, read},
};
use crate::command::ex_docmd_retired::normal_native;
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    ex_eval::{reovim_aborting, reovim_should_abort},
    text::reovim_text_skipwhite,
    value::mbyte::Position,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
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
        let local_so = super::slot_offset::<i64>(*super::ranges::window(), native::offset(23));
        let so = if *local_so >= 0 {
            local_so
        } else {
            native::scrolloff()
        };
        let command = if e.is_null() {
            ptr::null_mut()
        } else {
            (*e).do_ecmd_cmd
        };
        let mut old = MaybeUninit::<BufferReference>::uninit();
        super::ex_cmds_retired::set_bufref(old.as_mut_ptr().cast(), *super::ranges::buffer());
        let mut old = old.assume_init();
        let mut reference = MaybeUninit::<BufferReference>::uninit();
        'edit: {
            let other = if number != 0 {
                if number == read::<i32>(*super::ranges::buffer(), 3) {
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
                    && (*super::slot_offset::<*mut u8>(*super::ranges::buffer(), native::offset(0)))
                        .is_null()
                {
                    false
                } else {
                    if *full == 0 {
                        full = *super::slot_offset(*super::ranges::buffer(), native::offset(0));
                        short = *super::slot_offset(*super::ranges::buffer(), native::offset(1));
                    }
                    free_name = super::ex_cmds_retired::fix_fname(full);
                    if !free_name.is_null() {
                        full = free_name;
                    }
                    super::ex_docmd_retired::otherfile(full)
                }
            };
            if !other
                && !(*super::slot_offset::<*mut c_void>(
                    *super::ranges::buffer(),
                    native::offset(24),
                ))
                .is_null()
            {
                crate::command::ex_docmd_retired::check_arg_idx(*super::ranges::window());
                crate::command::ex_docmd_retired::maketitle();
                result = 1;
                break 'edit;
            }
            if ((!other && flags & 4 == 0)
                || (*super::slot_offset::<i32>(*super::ranges::buffer(), native::offset(2)) == 1
                    && flags & 0x31 == 0))
                && reovim_cmd_check_changed(
                    *super::ranges::buffer(),
                    if *super::buffer_commands::autowrite_all() != 0 {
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
                    *super::slot_offset::<i32>(*super::ranges::window(), native::offset(6));
                if flags & 0x30 == 0 {
                    if *super::buffer_commands::modifier_flags() & id(0) == 0 {
                        *super::slot_offset::<i32>(*super::ranges::window(), native::offset(6)) =
                            read(*super::ranges::buffer(), 3);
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
                            *super::slot_offset::<i32>(
                                *super::ranges::window(),
                                native::offset(6),
                            ) = read(added, 3);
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
                if *super::slot_offset::<i32>(buffer, native::offset(3)) != 0 {
                    let winbuf = *super::slot_offset::<*mut c_void>(
                        *super::ranges::window(),
                        native::offset(5),
                    );
                    if old_window.is_null()
                        && !winbuf.is_null()
                        && *super::slot_offset::<i32>(winbuf, native::offset(2)) > 1
                    {
                        *super::slot_offset::<i32>(winbuf, native::offset(2)) -= 1;
                    }
                    crate::message::emsg(
                        c"E1546: Cannot switch to a closing buffer".as_ptr().cast(),
                    );
                    break 'edit;
                }
                if *super::slot_offset::<i32>(*super::ranges::window(), native::offset(6))
                    == read::<i32>(buffer, 3)
                    && previous_alt != 0
                {
                    *super::slot_offset::<i32>(*super::ranges::window(), native::offset(6)) =
                        previous_alt;
                }
                old_buffer = !read::<*mut c_void>(buffer, 2).is_null();
                if old_buffer {
                    super::ex_cmds_retired::set_bufref(reference.as_mut_ptr().cast(), buffer);
                    super::ex_cmds_retired::reovim_buffer_check_timestamp(buffer);
                    if !super::ex_cmds_retired::bufref_valid(reference.as_mut_ptr().cast())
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
                    let name =
                        if (*super::slot_offset::<*mut u8>(buffer, native::offset(1))).is_null() {
                            ptr::null_mut()
                        } else {
                            reovim_xstrdup(*super::slot_offset(buffer, native::offset(1)))
                        };
                    let mut saved_new = MaybeUninit::<BufferReference>::uninit();
                    ptr::copy_nonoverlapping(
                        native::new_autocmd_buffer(),
                        saved_new.as_mut_ptr(),
                        1,
                    );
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
                        ptr::copy_nonoverlapping(
                            saved_new.as_ptr(),
                            native::new_autocmd_buffer(),
                            1,
                        );
                        break 'edit;
                    }
                    if reovim_aborting() {
                        reovim_xfree(name.cast());
                        ptr::copy_nonoverlapping(
                            saved_new.as_ptr(),
                            native::new_autocmd_buffer(),
                            1,
                        );
                        break 'edit;
                    }
                    if buffer == *super::ranges::buffer() {
                        auto_buffer = true;
                    } else {
                        let current_window = *super::ranges::window();
                        let was_buffer = *super::ranges::buffer();
                        *super::slot_offset::<bool>(current_window, native::offset(7)) = true;
                        *super::slot_offset::<i32>(buffer, native::offset(4)) += 1;
                        if *super::ranges::buffer() == old.buffer {
                            super::ex_cmds_retired::buf_copy_options(buffer, id(5));
                        }
                        crate::storage::undo::reovim_undo_sync(false);
                        let terminal = *super::slot_offset::<*mut c_void>(
                            *super::ranges::buffer(),
                            native::offset(24),
                        );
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
                            *super::slot_offset::<bool>(current_window, native::offset(7)) = false;
                        }
                        *super::slot_offset::<i32>(buffer, native::offset(4)) -= 1;
                        if reovim_aborting()
                            && !(*super::slot_offset::<*mut c_void>(
                                *super::ranges::window(),
                                native::offset(5),
                            ))
                            .is_null()
                        {
                            reovim_xfree(name.cast());
                            ptr::copy_nonoverlapping(
                                saved_new.as_ptr(),
                                native::new_autocmd_buffer(),
                                1,
                            );
                            break 'edit;
                        }
                        if !super::ex_cmds_retired::bufref_valid(
                            native::new_autocmd_buffer().cast(),
                        ) {
                            super::ex_cmds_retired::delbuf_msg(name);
                            ptr::copy_nonoverlapping(
                                saved_new.as_ptr(),
                                native::new_autocmd_buffer(),
                                1,
                            );
                            break 'edit;
                        }
                        if buffer == *super::ranges::buffer() {
                            if decremented && super::ex_cmds_retired::buf_valid(was_buffer) {
                                *super::slot_offset::<i32>(was_buffer, native::offset(2)) += 1;
                            }
                            if super::ex_cmds_retired::win_valid_any_tab(old_window)
                                && (*super::slot_offset::<*mut c_void>(
                                    old_window,
                                    native::offset(5),
                                ))
                                .is_null()
                            {
                                *super::slot_offset::<*mut c_void>(old_window, native::offset(5)) =
                                    was_buffer;
                            }
                            auto_buffer = true;
                        } else {
                            let window_buffer = *super::slot_offset::<*mut c_void>(
                                *super::ranges::window(),
                                native::offset(5),
                            );
                            if window_buffer.is_null()
                                || *super::slot_offset::<*mut c_void>(
                                    *super::ranges::window(),
                                    native::offset(8),
                                ) == super::slot_offset::<c_void>(
                                    window_buffer,
                                    native::offset(9),
                                )
                            {
                                *super::slot_offset::<*mut c_void>(
                                    *super::ranges::window(),
                                    native::offset(8),
                                ) = super::slot_offset(buffer, native::offset(9));
                            }
                            *super::slot_offset::<*mut c_void>(
                                *super::ranges::window(),
                                native::offset(5),
                            ) = buffer;
                            *super::ranges::buffer() = buffer;
                            *super::slot_offset::<i32>(buffer, native::offset(2)) += 1;
                            if !old_buffer && !e.is_null() {
                                super::ex_cmds_retired::set_file_options(true, e);
                                super::ex_cmds_retired::set_forced_fenc(e);
                            }
                        }
                        super::ex_cmds_retired::get_winopts(*super::ranges::buffer());
                        got_options = true;
                    }
                    reovim_xfree(name.cast());
                    ptr::copy_nonoverlapping(saved_new.as_ptr(), native::new_autocmd_buffer(), 1);
                }
                let mark =
                    super::slot_offset::<Position>(*super::ranges::window(), native::offset(25));
                (*mark).line = 1;
                (*mark).col = 0;
            } else {
                if flags & 0x30 != 0 || reovim_cmd_check_filename() == 0 {
                    break 'edit;
                }
                old_buffer = flags & 4 != 0;
            }
            *super::display::disabled() += 1;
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
            *super::slot_offset::<bool>(*super::ranges::buffer(), native::offset(10)) = false;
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
                let name = if (*super::slot_offset::<*mut u8>(buffer, native::offset(1))).is_null()
                {
                    ptr::null_mut()
                } else {
                    reovim_xstrdup(*super::slot_offset(buffer, native::offset(1)))
                };
                super::ex_cmds_retired::set_bufref(reference.as_mut_ptr().cast(), buffer);
                if *super::slot_offset::<i32>(*super::ranges::buffer(), native::offset(11)) & 4 == 0
                    && (*native::undo_reload() < 0 || lines() as i64 <= *native::undo_reload())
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
                if !super::ex_cmds_retired::bufref_valid(reference.as_mut_ptr().cast()) {
                    super::ex_cmds_retired::delbuf_msg(name);
                    break 'edit;
                }
                reovim_xfree(name.cast());
                if buffer != *super::ranges::buffer() || reovim_aborting() {
                    break 'edit;
                }
                super::ex_cmds_retired::buf_clear_file(*super::ranges::buffer());
                (*super::slot_offset::<Position>(*super::ranges::buffer(), native::offset(12)))
                    .line = 0;
                (*super::slot_offset::<Position>(*super::ranges::buffer(), native::offset(13)))
                    .line = 0;
            }
            result = 1;
            if !other {
                *super::slot_offset::<i32>(*super::ranges::buffer(), native::offset(11)) &= !8;
            }
            crate::command::ex_docmd_retired::check_arg_idx(*super::ranges::window());
            if !auto_buffer {
                super::ex_cmds_retired::curwin_init();
                let mut tab = *super::ranges::first_tab();
                while !tab.is_null() {
                    let mut window = if tab == *super::ranges::tab() {
                        *super::ranges::first_window()
                    } else {
                        reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                            .read(reovim_state::typed_refs::tab::FIRST)
                    };
                    while !window.is_null() {
                        if *super::slot_offset::<*mut c_void>(window, native::offset(5))
                            == *super::ranges::buffer()
                        {
                            super::ex_cmds_retired::foldUpdateAll(window);
                        }
                        window = read(window, 5);
                    }
                    tab = read(tab, 10);
                }
                crate::value::window::frame::direct::do_autochdir();
                let position = *cursor();
                topline = *super::slot_offset::<i32>(*super::ranges::window(), native::offset(14));
                if !old_buffer {
                    reovim_base::editor_globals::set_swap_exists_action(id(9));
                    *super::slot_offset::<i32>(*super::ranges::buffer(), native::offset(11)) |= 2;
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
                if *super::slot_offset::<i32>(*super::ranges::window(), native::offset(14))
                    == topline
                {
                    topline = 0;
                }
                super::ex_cmds_retired::changed_line_abv_curs();
                crate::command::ex_docmd_retired::maketitle();
            }
            if *super::slot_offset::<i32>(*super::ranges::window(), native::offset(15)) != 0 {
                super::ex_cmds_retired::diff_buf_add(*super::ranges::buffer());
                super::ex_cmds_retired::diff_invalidate(*super::ranges::buffer());
            }
            if got_options
                && *super::slot_offset::<i32>(*super::ranges::window(), native::offset(16)) != 0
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
                    if saved_column >= 0 && *native::startofline() == 0 {
                        (*cursor()).col = saved_column;
                        super::ex_cmds_retired::check_cursor_col(*super::ranges::window());
                        (*cursor()).extra = 0;
                        *super::slot_offset::<i32>(*super::ranges::window(), native::offset(17)) =
                            1;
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
                    && !*super::buffer_commands::exiting()
                    && *crate::ex_eval::retired::life::verbose() == 0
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
            *super::slot_offset::<i64>(*super::ranges::buffer(), native::offset(18)) =
                crate::os_time::reovim_os_time() as i64;
            if !command.is_null() {
                reovim_do_cmdline(command, None, ptr::null_mut(), 1);
            }
            if *super::slot_offset::<i16>(*super::ranges::buffer(), native::offset(19)) & 1 != 0 {
                super::ex_cmds_retired::keymap_init();
            }
            *super::display::disabled() -= 1;
            redraw_inc = false;
            if !reovim_base::editor_globals::skip_redraw() {
                let saved = *so;
                if topline == 0 && command.is_null() {
                    *so = 999;
                }
                super::ex_docmd_retired::update_topline(*super::ranges::window());
                *super::slot_offset::<i32>(*super::ranges::window(), native::offset(20)) =
                    super::ex_cmds_retired::plines_m_win_fill(
                        *super::ranges::window(),
                        1,
                        *super::slot_offset::<i32>(*super::ranges::window(), native::offset(14)),
                    );
                *so = saved;
                super::ex_docmd_retired::redraw_curbuf_later(id(19));
            }
            crate::value::window::frame::direct::do_autochdir();
        }
        if super::ex_cmds_retired::bufref_valid((&mut old as *mut BufferReference).cast())
            && !(*super::slot_offset::<*mut c_void>(old.buffer, native::offset(24))).is_null()
        {
            super::ex_cmds_retired::terminal_check_size(*super::slot_offset(
                old.buffer,
                native::offset(24),
            ));
        }
        if (!super::ex_cmds_retired::bufref_valid((&mut old as *mut BufferReference).cast())
            || *super::ranges::buffer() != old.buffer)
            && !(*super::slot_offset::<*mut c_void>(*super::ranges::buffer(), native::offset(24)))
                .is_null()
        {
            super::ex_cmds_retired::terminal_check_size(*super::slot_offset(
                *super::ranges::buffer(),
                native::offset(24),
            ));
        }
        if redraw_inc {
            *super::display::disabled() -= 1;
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
