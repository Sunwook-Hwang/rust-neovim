//! Buffer editing and reloading policy, including reentrant autocommand recovery.
use super::{
    buffer_commands::{reovim_cmd_check_changed, reovim_cmd_check_filename},
    commandline::run_lines,
    ex_cmds_retired::file_edit_native as native,
    ranges::{lines, live_buffer, live_buffer_mut, live_window},
};
use crate::command::ex_docmd_retired::normal_native;
use crate::ex_eval::{reovim_aborting, reovim_should_abort};
use core::ffi::CStr;
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::{self, BufferNumber};
use reovim_base::command_window::{self, CommandWindow};
use reovim_base::typed_refs::Link;
use reovim_base::typed_refs::{LiveBuffer, LiveWindow, SynBlockTag, buf, fmark, synblock, win};
use reovim_base::window_cursor::{
    current_mut, cursor, set_cursor_col, set_cursor_line, update_cursor,
};
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;
fn id(index: usize) -> i32 {
    native::id(index)
}
/// The name of `buffer`, kept for the message that an autocommand deleted it.
fn buffer_name(buffer: LiveBuffer<'_>) -> CString {
    CString::new(buffer.read_cstr_bytes(buf::FNAME)).unwrap_or_default()
}

/// The window `id` while a tab page lists it.
fn listed(id: WindowId) -> Option<LiveWindow<'static>> {
    id.live()
        .filter(|window| crate::value::window::control::win_valid(window.as_ptr()))
}

/// Counts one lock more or less on `buffer`; nothing to do once it was wiped out.
fn lock(buffer: BufferNumber, change: i32) {
    if let Some(mut buffer) = buffer.get_mut() {
        buffer.update(buf::LOCKED, |locks| *locks += change);
    }
}

/// Whether `window` uses the syntax of `buffer`, not one of its own (`:ownsyntax`).
fn own_syntax(window: LiveWindow<'_>, buffer: LiveBuffer<'_>) -> bool {
    window.read(win::SYNTAX) == Link::from(buffer.sub_ref(buf::SYNBLOCK))
}

/// Starts an empty buffer in the current window. `flags`: the `ECMD_` ones.
pub(super) fn edit_new_buffer(flags: i32) {
    do_ecmd(0, None, None, None, 0, flags, None);
}

/// Opens buffer `number`, or the file `full` when it is 0, in the current window (nvim's
/// `do_ecmd()`): 1 when it did, 0 when not.
///
/// The names are copied first: an autocommand may free the text that they come from. Windows and
/// buffers are looked up again by their IDs after everything that can run user code.
pub fn do_ecmd(
    number: i32,
    full: Option<&CStr>,
    short: Option<&CStr>,
    e: Option<&ExCommand<'_>>,
    mut new_line: i32,
    flags: i32,
    old_window: Option<LiveWindow<'_>>,
) -> i32 {
    let mut full = full.map(CStr::to_owned);
    let mut short = short.map(CStr::to_owned);
    let mut old_window = old_window.and_then(LiveWindow::id);
    let mut auto_buffer = false;
    let mut swap_command = false;
    let mut result = 0;
    let mut topline = 0;
    let mut new_column = -1;
    let mut saved_column = -1;
    let mut got_options = false;
    let mut read_flags = 0;
    let mut redraw_inc = false;
    // The window whose 'scrolloff' is used; `None` for the global value.
    let scrolloff_window = Some(live_window())
        .filter(|window| window.read(win::SCROLLOFF) >= 0)
        .and_then(LiveWindow::id);
    let command = e.and_then(ExCommand::plus_cmd);
    let mut old = BufferNumber::of(live_buffer());
    'edit: {
        let other = if number != 0 {
            if number == live_buffer().read(reovim_state::typed_refs::buf::NUMBER) {
                return 1;
            }
            true
        } else {
            let shared = short.is_none();
            if shared {
                short.clone_from(&full);
            }
            if native::INSENSITIVE
                && let Some(name) = &mut short
                && let Some(fixed) = crate::paths::identity::fix_case(name)
            {
                *name = fixed;
                if shared {
                    full.clone_from(&short);
                }
            }
            let unnamed = full.as_ref().is_some_and(|name| name.is_empty());
            if flags & 0x30 != 0 && (unnamed || full.is_none()) {
                break 'edit;
            }
            if unnamed && !live_buffer().has_text(buf::FULL_NAME) {
                false
            } else {
                if unnamed {
                    full = live_buffer()
                        .read_cstr(buf::FULL_NAME)
                        .map(|name| name.to_owned());
                    short = live_buffer()
                        .read_cstr(buf::FNAME)
                        .map(|name| name.to_owned());
                }
                full = full.map(|name| crate::paths::native::fix_name_text(&name));
                full.as_deref().is_none_or(|name| {
                    crate::value::window::otherfile_buf(
                        Some(live_buffer()),
                        Some(name),
                        None,
                        false,
                    )
                })
            }
        };
        if !other && !live_buffer().read(buf::TERMINAL).is_null() {
            crate::command::ex_docmd_retired::check_arg_idx(live_window());
            crate::command::ex_docmd_retired::maketitle();
            result = 1;
            break 'edit;
        }
        if ((!other && flags & 4 == 0)
            || (live_buffer().read(buf::WINDOWS) == 1 && flags & 0x31 == 0))
            && reovim_cmd_check_changed(
                live_buffer(),
                if reovim_base::option_values::AUTOWRITEALL.get() {
                    1
                } else {
                    0
                } | if other { 0 } else { 2 }
                    | if flags & 8 != 0 { 4 } else { 0 }
                    | if e.is_none() { 0 } else { 16 },
            )
        {
            if number == 0 && other && full.is_some() {
                super::ex_cmds_retired::setaltfname(
                    full.as_deref(),
                    short.as_deref(),
                    new_line.max(0),
                );
            }
            break 'edit;
        }
        super::ex_cmds_retired::reset_VIsual();
        old_window = old_window.filter(|&window| listed(window).is_some());
        swap_command = super::ex_cmds_retired::retired_set_swapcommand(command, new_line);
        let old_buffer;
        if other {
            let previous_alt = live_window().read(win::ALT_FNUM);
            if flags & 0x30 == 0 {
                if super::buffer_commands::modifier_flags() & id(0) == 0 {
                    current_mut().write(win::ALT_FNUM, live_buffer().number());
                }
                if let Some(window) = old_window.and_then(WindowId::live) {
                    super::ex_cmds_retired::buflist_altfpos(window.as_ptr());
                }
            }
            let buffer = if number != 0 {
                BufferNumber::from(number)
            } else {
                if flags & 0x30 != 0 {
                    let line = command.map_or(0, |command| {
                        (reovim_base::text::atol(command.to_bytes()) as i32).max(1)
                    });
                    let added = crate::value::window::frame::direct::buflist_new(
                        full.as_deref(),
                        short.as_deref(),
                        line,
                        id(1),
                    );
                    if let Some(added) = added
                        && flags & 0x20 != 0
                    {
                        current_mut().write(win::ALT_FNUM, added.as_ref().number());
                    }
                    break 'edit;
                }
                let buffer = crate::value::window::frame::direct::buflist_new(
                    full.as_deref(),
                    short.as_deref(),
                    0,
                    id(2) | if flags & 2 != 0 { 0 } else { id(3) },
                )
                .map_or(BufferNumber::NONE, |b| BufferNumber::of(b.into_ref()));
                if old_window.is_some() {
                    old_window = live_window().id();
                }
                old = BufferNumber::of(live_buffer());
                buffer
            };
            let Some(target) = buffer.get() else {
                break 'edit;
            };
            if target.read(buf::SPLIT_LOCK) != 0 {
                if old_window.is_none()
                    && let Some(shown) = live_window().buffer()
                    && shown.read(buf::WINDOWS) > 1
                {
                    shown.to_mut().update(buf::WINDOWS, |windows| *windows -= 1);
                }
                crate::message::emsg_cstr(c"E1546: Cannot switch to a closing buffer");
                break 'edit;
            }
            if live_window().read(win::ALT_FNUM) == target.number() && previous_alt != 0 {
                current_mut().write(win::ALT_FNUM, previous_alt);
            }
            old_buffer = !target.read(buf::MEMFILE).is_null();
            if old_buffer {
                super::ex_cmds_retired::reovim_buffer_check_timestamp(target.as_ptr());
                if !buffer.is_live() || !old.names(Some(live_buffer())) || reovim_aborting() {
                    break 'edit;
                }
            }
            if (old_buffer && new_line == 0) || new_line == -1 {
                let position = crate::storage::buffer_retired::buflist_findfmark_live(buffer.get())
                    .read(fmark::POSITION);
                new_line = position.line;
                saved_column = position.col;
            }
            if !buffer.names(Some(live_buffer())) {
                assert_eq!(command_window::buffer(), BufferNumber::NONE);
                let name = buffer_name(target);
                let saved_type = reovim_base::editor_globals::cmdwin_type();
                reovim_base::editor_globals::set_cmdwin_type(0);
                let saved_windows = command_window::set_open(CommandWindow::default());
                let saved_new = buffer_store::set_entering(buffer);
                crate::autocmd::fire(crate::autocmd::AutoEvent::current(id(4)));
                reovim_base::editor_globals::set_cmdwin_type(saved_type);
                command_window::set_open(saved_windows);
                if !buffer_store::entering().is_live() {
                    super::ex_cmds_retired::delbuf_msg(&name);
                    buffer_store::set_entering(saved_new);
                    break 'edit;
                }
                if reovim_aborting() {
                    buffer_store::set_entering(saved_new);
                    break 'edit;
                }
                if buffer.names(Some(live_buffer())) {
                    auto_buffer = true;
                } else {
                    let current_window = live_window().id();
                    let was_buffer = BufferNumber::of(live_buffer());
                    current_mut().write(win::LOCKED, true);
                    lock(buffer, 1);
                    if old.names(Some(live_buffer())) {
                        // SAFETY: `target` still counts a lock, so no autocommand could free it.
                        unsafe { super::ex_cmds_retired::buf_copy_options(target.as_ptr(), id(5)) };
                    }
                    crate::storage::undo::reovim_undo_sync(false);
                    let terminal = live_buffer().read(buf::TERMINAL);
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
                        old_window.and_then(WindowId::live),
                        crate::value::window::host::curbuf_live_mut(),
                        action,
                        false,
                        false,
                    );
                    if let Some(window) = current_window.and_then(listed) {
                        window.to_mut().write(win::LOCKED, false);
                    }
                    lock(buffer, -1);
                    if reovim_aborting() && live_window().buffer().is_some() {
                        buffer_store::set_entering(saved_new);
                        break 'edit;
                    }
                    let Some(target) = buffer_store::entering().get() else {
                        super::ex_cmds_retired::delbuf_msg(&name);
                        buffer_store::set_entering(saved_new);
                        break 'edit;
                    };
                    if Some(target) == crate::value::window::host::curbuf_live() {
                        let was = was_buffer.get_mut();
                        if decremented && let Some(mut was) = was_buffer.get_mut() {
                            was.update(buf::WINDOWS, |windows| *windows += 1);
                        }
                        if let Some(window) = old_window.and_then(WindowId::live)
                            && super::ex_cmds_retired::win_valid_any_tab(window.as_ptr())
                            && window.buffer().is_none()
                        {
                            // nvim keeps the address of a buffer that was wiped out here.
                            window.to_mut().set_buffer(was.map(|was| was.raw()));
                        }
                        auto_buffer = true;
                    } else {
                        let window = live_window();
                        if window
                            .buffer()
                            .is_none_or(|shown| own_syntax(window, shown))
                        {
                            window
                                .to_mut()
                                .write(win::SYNTAX, target.sub_ref(buf::SYNBLOCK).into());
                        }
                        window.to_mut().set_buffer(Some(target.raw()));
                        reovim_base::live_state::set_current_buffer(Some(target));
                        target
                            .to_mut()
                            .update(buf::WINDOWS, |windows| *windows += 1);
                        if !old_buffer && let Some(command) = e {
                            super::ex_cmds_retired::set_file_options(true, Some(command));
                            super::ex_cmds_retired::set_forced_fenc(command);
                        }
                    }
                    super::ex_cmds_retired::get_winopts(crate::value::window::host::curbuf_live());
                    got_options = true;
                }
                buffer_store::set_entering(saved_new);
            }
            current_mut().update(win::PCMARK, |mark| {
                mark.line = 1;
                mark.col = 0;
            });
        } else {
            if flags & 0x30 != 0 || reovim_cmd_check_filename() == 0 {
                break 'edit;
            }
            old_buffer = flags & 4 != 0;
        }
        reovim_base::editor_globals::adjust_redrawing_disabled(1);
        redraw_inc = true;
        let buffer = BufferNumber::of(live_buffer());
        if flags & 2 != 0 || reovim_base::editor_globals::keep_help_flag() {
            super::help::prepare_help_buffer();
        } else if !live_buffer().is_help() {
            crate::value::window::frame::direct::set_buflisted(1);
        }
        if !buffer.names(Some(live_buffer())) || reovim_aborting() {
            break 'edit;
        }
        live_buffer_mut().write(buf::DID_FILETYPE, false);
        if !other && !old_buffer {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_set_last_cursor(live_window());
            if new_line == -1 || new_line == 0 {
                let position = cursor();
                new_line = position.line;
                saved_column = position.col;
            }
            let buffer = BufferNumber::of(live_buffer());
            let name = buffer_name(live_buffer());
            if live_buffer().read(buf::FLAGS) & 4 == 0
                && (reovim_base::option_values::UNDORELOAD.get() < 0
                    || lines() as i64 <= reovim_base::option_values::UNDORELOAD.get())
            {
                crate::storage::undo::reovim_undo_sync(false);
                if crate::storage::undo::save::save_common(
                    &mut live_buffer_mut(),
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
            if !buffer.is_live() {
                super::ex_cmds_retired::delbuf_msg(&name);
                break 'edit;
            }
            if !buffer.names(Some(live_buffer())) || reovim_aborting() {
                break 'edit;
            }
            super::ex_cmds_retired::buf_clear_file(crate::value::window::host::curbuf_live_mut());
            let mut cleared = live_buffer_mut();
            cleared.update(buf::OP_START, |mark| mark.line = 0);
            cleared.update(buf::OP_END, |mark| mark.line = 0);
        }
        result = 1;
        if !other {
            live_buffer_mut().update(buf::FLAGS, |flags| *flags &= !8);
        }
        crate::command::ex_docmd_retired::check_arg_idx(live_window());
        if !auto_buffer {
            super::ex_cmds_retired::curwin_init();
            for window in live_buffer().windows() {
                crate::fold::update_all(&mut window.to_mut());
            }
            crate::value::window::frame::direct::do_autochdir();
            let position = cursor();
            topline = live_window().read(win::TOPLINE);
            if !old_buffer {
                reovim_base::editor_globals::set_swap_exists_action(id(9));
                live_buffer_mut().update(buf::FLAGS, |flags| *flags |= 2);
                if flags & 0x40 != 0 {
                    read_flags |= id(10);
                }
                if reovim_should_abort(crate::value::window::frame::direct::open_buffer(
                    false,
                    e.map(|e| &**e),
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
            crate::command::ex_docmd_retired::check_arg_idx(live_window());
            let current = cursor();
            let moved = current.line != position.line
                || current.col != position.col
                || current.extra != position.extra;
            if moved
                && (current.line != position.line
                    || current.col as isize
                        != crate::value::expression::text::cursor_line_white_columns())
            {
                new_line = current.line;
                new_column = current.col;
            }
            if live_window().read(win::TOPLINE) == topline {
                topline = 0;
            }
            super::ex_cmds_retired::changed_line_abv_curs();
            crate::command::ex_docmd_retired::maketitle();
        }
        if live_window().read(win::DIFF) != 0 {
            super::ex_cmds_retired::diff_buf_add(
                crate::value::window::host::curbuf_live().expect("live curbuf"),
            );
            super::ex_cmds_retired::diff_invalidate(live_buffer().as_ptr());
        }
        if got_options
            && live_window().read(win::SPELL) != 0
            && live_window()
                .read_linked::<SynBlockTag>(win::SYNTAX)
                .is_some_and(|syntax| syntax.first_byte(synblock::SPELL_LANGUAGE) != 0)
        {
            super::ex_cmds_retired::parse_spelllang(super::ranges::cur_window());
        }
        if command.is_none() {
            if new_column >= 0 {
                update_cursor(|cursor| {
                    cursor.line = new_line;
                    cursor.col = new_column;
                });
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(live_window());
            } else if new_line > 0 {
                set_cursor_line(new_line);
                super::ex_cmds_retired::check_cursor_lnum(live_window());
                if saved_column >= 0 && !reovim_base::option_values::STARTOFLINE.get() {
                    set_cursor_col(saved_column);
                    super::ex_cmds_retired::check_cursor_col(live_window());
                    update_cursor(|cursor| cursor.extra = 0);
                    current_mut().set_curswant_outdated(true);
                } else {
                    crate::command::ex_docmd_retired::beginline(id(15));
                }
            } else {
                if reovim_base::editor_globals::exmode_active() {
                    set_cursor_line(lines());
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
        live_buffer_mut().write(buf::LAST_USED, crate::os_time::reovim_os_time() as i64);
        if command.is_some() {
            run_lines(command, None, 1);
        }
        if live_buffer().read(buf::KEYMAP_STATE) & 1 != 0 {
            super::ex_cmds_retired::keymap_init();
        }
        reovim_base::editor_globals::adjust_redrawing_disabled(-1);
        redraw_inc = false;
        if !reovim_base::editor_globals::skip_redraw() {
            let scrolloff = |value: Option<i64>| match scrolloff_window {
                None => {
                    let old = reovim_base::option_values::SCROLLOFF.get();
                    if let Some(value) = value {
                        reovim_base::option_values::SCROLLOFF.set(value);
                    }
                    old
                }
                // The window may be gone, and its option with it.
                Some(window) => window.live_mut().map_or(0, |mut window| {
                    let old = window.read(win::SCROLLOFF);
                    if let Some(value) = value {
                        window.write(win::SCROLLOFF, value);
                    }
                    old
                }),
            };
            let saved = scrolloff((topline == 0 && command.is_none()).then_some(999));
            super::ex_docmd_retired::update_topline(live_window());
            let window = live_window();
            let filled =
                super::ex_cmds_retired::plines_m_win_fill(window, 1, window.read(win::TOPLINE));
            window.to_mut().write(win::SCROLLBIND_POS, filled);
            scrolloff(Some(saved));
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
    if !old.names(Some(live_buffer())) {
        let cur_term = live_buffer().read(buf::TERMINAL);
        if !cur_term.is_null() {
            super::ex_cmds_retired::terminal_check_size(cur_term);
        }
    }
    if redraw_inc {
        reovim_base::editor_globals::adjust_redrawing_disabled(-1);
    }
    if swap_command {
        crate::value::expression::evaluator::vars::set_vim_string(id(20), None);
    }
    result
}
