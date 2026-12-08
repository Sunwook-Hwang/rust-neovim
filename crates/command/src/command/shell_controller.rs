//! Shell, bang expansion, filter and terminal-command controllers.
use super::{
    buffer_commands::reovim_cmd_autowrite_all,
    ex_cmds_retired::{
        shell_native as native, substitution_native as sub, write_controller_native as wc,
    },
    operations::cursor,
    ranges::{Exarg, lines},
    substitution::{reovim_filter_command, reovim_filter_has_previous},
    write_commands::reovim_write_secure,
};
use crate::command::ex_docmd_retired::normal_native;
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz},
    text::reovim_text_skipwhite,
    value::mbyte::Position,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
fn shell_error(kind: i32, text: *const u8) {
    // SAFETY: Static format strings are NUL-terminated; `text` is valid when required by `kind`.
    unsafe {
        match kind {
            0 => {
                crate::message::emsg(c"E483: Can't get temp file name".as_ptr().cast());
            }
            1 => {
                crate::message::semsg_fmt(
                    c"E482: Can't create file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            2 => {
                crate::message::semsg_fmt(
                    c"E485: Can't read file %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            3 => {
                crate::message::emsg(
                    c"E135: *Filter* Autocommands must not change current buffer"
                        .as_ptr()
                        .cast(),
                );
            }
            _ => {
                crate::message::emsg(c"E91: 'shell' option is empty".as_ptr().cast());
            }
        }
    }
}
use native::id;
/// # Safety
/// Shell callbacks retain command borrowing and live message/autocommand state.
pub(crate) unsafe extern "C-unwind" fn reovim_do_shell(cmd: *mut u8, flags: i32) {
    unsafe {
        if reovim_write_secure() {
            crate::message::reovim_msg_end();
            return;
        }
        crate::message::msg_putchar(13);
        crate::message::msg_putchar(10);
        if *native::warning() != 0
            && reovim_base::editor_globals::autocmd_busy() == 0
            && reovim_base::editor_globals::msg_silent() == 0
        {
            let mut buffer = *super::ranges::first_buffer();
            while !buffer.is_null() {
                if super::ex_cmds_retired::bufIsChanged(buffer) {
                    crate::message::reovim_msg_puts(
                        c"[No write since last change]\n".as_ptr().cast(),
                    );
                    break;
                }
                buffer = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::NEXT);
            }
        }
        super::ex_cmds_retired::ui_cursor_goto(
            *native::message_row(),
            reovim_base::editor_globals::msg_col(),
        );
        crate::os_shell::reovim_call_shell(cmd, flags, ptr::null_mut());
        if reovim_base::editor_globals::msg_silent() == 0 {
            reovim_base::editor_globals::set_msg_didout(true);
        }
        *native::did_timestamps() = false;
        reovim_base::editor_globals::set_need_check_timestamps(true);
        *native::message_row() = *super::ex_cmds_retired::printing_native::rows() - 1;
        reovim_base::editor_globals::set_msg_col(0);
        crate::autocmd::apply_autocmds(
            id(0),
            ptr::null(),
            ptr::null(),
            false,
            *super::ranges::buffer(),
        );
    }
}
/// Expand `!` (previous bang command) and unescape `\!` in `:!` / filter arguments.
/// Returns `None` when a previous command is required (`force` or unescaped `!`)
/// and `previous` is `None`.
pub(crate) fn expand_bang_command(
    arg: &[u8],
    previous: Option<&[u8]>,
    force: bool,
) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(arg.len() + 1);
    let mut need_prev = force;
    let mut tail = arg;
    loop {
        if need_prev {
            out.extend_from_slice(previous?);
        }
        let start = out.len();
        out.extend_from_slice(tail);
        let mut i = start;
        let mut removed = 0usize;
        let mut found_bang = false;
        while i < out.len() {
            if out[i] == b'!' {
                if i > 0 && out[i - 1] == b'\\' {
                    out.remove(i - 1);
                    removed += 1;
                } else {
                    let tail_bang = (i - start) + removed;
                    tail = &tail[tail_bang + 1..];
                    out.truncate(i);
                    need_prev = true;
                    found_bang = true;
                    break;
                }
            }
            i += 1;
        }
        if !found_bang {
            return Some(out);
        }
    }
}

/// Wrap `cmd` with `quote` on both sides and append a trailing NUL byte.
pub(crate) fn wrap_shell_quote_cstr(cmd: &[u8], quote: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(cmd.len() + 2 * quote.len() + 1);
    out.extend_from_slice(quote);
    out.extend_from_slice(cmd);
    out.extend_from_slice(quote);
    out.push(0);
    out
}

/// # Safety
/// Command expansion retains Native allocator ownership and scans escaped bang bytes in order; filter callbacks may recurse.
pub(crate) unsafe extern "C-unwind" fn reovim_do_bang(
    addresses: i32,
    e: *mut Exarg,
    force: bool,
    input: bool,
    output: bool,
) {
    // SAFETY: `e` is a valid `Exarg` and shell/filter globals are initialized for the call.
    unsafe {
        let first = (*e).line1;
        let last = (*e).line2;
        let scroll = reovim_base::editor_globals::msg_scroll();
        if reovim_write_secure() {
            return;
        }
        if addresses == 0 {
            reovim_base::editor_globals::set_msg_scroll(0);
            reovim_cmd_autowrite_all();
            reovim_base::editor_globals::set_msg_scroll(scroll);
        }
        let arg_bytes = CStr::from_ptr(reovim_text_skipwhite((*e).arg).cast()).to_bytes();
        let prev_bytes = (!(*sub::previous()).is_null())
            .then(|| CStr::from_ptr((*sub::previous()).cast()).to_bytes());
        let Some(expanded) = expand_bang_command(arg_bytes, prev_bytes, force) else {
            let _ = reovim_filter_has_previous();
            return;
        };
        if !expanded.is_empty() {
            let owned = reovim_xmemdupz(expanded.as_ptr().cast(), expanded.len()).cast::<u8>();
            reovim_xfree((*sub::previous()).cast());
            *sub::previous() = owned;
        }
        if *native::bang_redo() {
            if reovim_filter_has_previous() == 0 {
                return;
            }
            let escaped = super::ex_docmd_retired::vim_strsave_escaped(
                *sub::previous(),
                c"%#".as_ptr().cast(),
            );
            super::ex_cmds_retired::AppendToRedobuffLit(escaped, -1);
            reovim_xfree(escaped.cast());
            super::ex_cmds_retired::AppendToRedobuff(c"\n".as_ptr().cast());
            *native::bang_redo() = false;
        }
        let mut local_cmd = Vec::new();
        let command = if **sub::shell_quote() != 0 {
            let quote = CStr::from_ptr((*sub::shell_quote()).cast()).to_bytes();
            let prev = if (*sub::previous()).is_null() {
                b"".as_slice()
            } else {
                CStr::from_ptr((*sub::previous()).cast()).to_bytes()
            };
            local_cmd = wrap_shell_quote_cstr(prev, quote);
            local_cmd.as_mut_ptr()
        } else if !expanded.is_empty() {
            *sub::previous()
        } else {
            local_cmd.push(0);
            local_cmd.as_mut_ptr()
        };
        if addresses == 0 {
            crate::message::reovim_msg_start();
            crate::message::reovim_msg_ext_set_kind(c"shell_cmd".as_ptr().cast());
            crate::message::msg_putchar(58);
            crate::message::msg_putchar(33);
            crate::message::reovim_msg_outtrans(command, 0, false);
            crate::message::reovim_msg_clr_eos();
            super::ex_cmds_retired::ui_cursor_goto(
                *native::message_row(),
                reovim_base::editor_globals::msg_col(),
            );
            reovim_do_shell(command, 0);
        } else {
            reovim_do_filter(first, last, e, command, input, output);
            crate::autocmd::apply_autocmds(
                id(1),
                ptr::null(),
                ptr::null(),
                false,
                *super::ranges::buffer(),
            );
        }
    }
}
/// # Safety
/// Filter file/pipe services may reenter or change current buffers; modifier/counter restoration follows Native branch ordering.
pub(crate) unsafe extern "C-unwind" fn reovim_do_filter(
    first: i32,
    last: i32,
    e: *mut Exarg,
    cmd: *mut u8,
    input: bool,
    output: bool,
) {
    unsafe {
        let mut itmp = ptr::null_mut();
        let mut otmp = ptr::null_mut();
        let original = *super::ranges::buffer();
        let mut shell_flags = 0;
        let original_start =
            *super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 0);
        let original_end =
            *super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 1);
        let temp = *native::temp_files();
        if *cmd == 0 {
            return;
        }
        let modifier = ptr::addr_of_mut!((*native::modifiers()).flags);
        let saved_modifiers = *modifier;
        *modifier &= !id(2);
        let saved_cursor = *cursor();
        let mut count = last - first + 1;
        (*cursor()).line = first;
        (*cursor()).col = 0;
        super::ex_cmds_retired::changed_line_abv_curs();
        super::ex_cmds_retired::invalidate_botline_win(*super::ranges::window());
        let mut restore_cursor = false;
        'filter: {
            if output {
                shell_flags |= id(3);
            }
            if !input && output && temp == 0 {
                shell_flags |= id(4);
                (*cursor()).line = last;
            } else if input && !output && temp == 0 {
                shell_flags |= id(5);
                (*super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 0))
                    .line = first;
                (*super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 1))
                    .line = last;
            } else if input && output && temp == 0 {
                shell_flags |= id(4) | id(5);
                (*super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 0))
                    .line = first;
                (*super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 1))
                    .line = last;
                (*cursor()).line = last;
            } else {
                if input {
                    itmp = super::ex_cmds_retired::vim_tempname();
                    if itmp.is_null() {
                        shell_error(0, ptr::null());
                        break 'filter;
                    }
                }
                if output {
                    otmp = super::ex_cmds_retired::vim_tempname();
                    if otmp.is_null() {
                        shell_error(0, ptr::null());
                        break 'filter;
                    }
                }
            }
            *super::buffer_commands::no_wait() += 1;
            if !itmp.is_null()
                && super::ex_cmds_retired::buf_write(
                    *super::ranges::buffer(),
                    itmp,
                    ptr::null_mut(),
                    first,
                    last,
                    e.cast(),
                    false,
                    false,
                    false,
                    true,
                ) == 0
            {
                if !*crate::upcalls_l6_ui::reovim_upcall_l6u_ext().add(4) {
                    crate::message::msg_putchar(10);
                }
                *super::buffer_commands::no_wait() -= 1;
                if !crate::ex_eval::aborting() {
                    shell_error(1, itmp);
                }
                break 'filter;
            }
            if *super::ranges::buffer() != original {
                break 'filter;
            }
            if !output {
                crate::message::msg_putchar(10);
            }
            let command = reovim_filter_command(cmd, itmp, otmp, input);
            super::ex_cmds_retired::ui_cursor_goto(
                *super::ex_cmds_retired::printing_native::rows() - 1,
                0,
            );
            if output {
                if crate::storage::undo::reovim_undo_save_current(last, last + 1) == 0 {
                    reovim_xfree(command.cast());
                    restore_cursor = true;
                    break 'filter;
                }
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(id(6));
            }
            let mut read_count = lines();
            crate::os_shell::reovim_call_shell(command, id(7) | shell_flags, ptr::null_mut());
            reovim_xfree(command.cast());
            *native::did_timestamps() = false;
            reovim_base::editor_globals::set_need_check_timestamps(true);
            crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
            *super::operations::interrupted() = false;
            if output {
                if !otmp.is_null() {
                    if super::ex_cmds_retired::readfile(
                        otmp,
                        ptr::null_mut(),
                        last,
                        0,
                        i32::MAX,
                        e,
                        id(8),
                        false,
                    ) != 1
                    {
                        if !crate::ex_eval::aborting() {
                            crate::message::msg_putchar(10);
                            shell_error(2, otmp);
                        }
                        restore_cursor = true;
                        break 'filter;
                    }
                    if *super::ranges::buffer() != original {
                        break 'filter;
                    }
                }
                read_count = lines() - read_count;
                if shell_flags & id(4) != 0 {
                    (*super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 0))
                        .line = last + 1;
                    (*super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 1))
                        .line = (*cursor()).line;
                    crate::storage::change::reovim_change_line_marks(last, read_count, false);
                }
                if input {
                    if *modifier & id(9) != 0
                        || !CStr::from_ptr((*wc::cpoptions()).cast())
                            .to_bytes()
                            .contains(&(id(10) as u8))
                    {
                        if read_count >= count {
                            super::ex_cmds_retired::mark_adjust(first, last, count, 0, id(11));
                        } else {
                            super::ex_cmds_retired::mark_adjust(
                                first,
                                first + read_count - 1,
                                count,
                                0,
                                id(11),
                            );
                            super::ex_cmds_retired::mark_adjust(
                                first + read_count,
                                last,
                                i32::MAX,
                                0,
                                id(11),
                            );
                        }
                    }
                    (*cursor()).line = first;
                    crate::storage::change::reovim_change_delete_lines(count, true);
                    (*super::slot_at::<Position>(
                        *super::ranges::buffer(),
                        native::offsets(),
                        0,
                    ))
                    .line -= count;
                    (*super::slot_at::<Position>(
                        *super::ranges::buffer(),
                        native::offsets(),
                        1,
                    ))
                    .line -= count;
                    super::ex_cmds_retired::write_lnum_adjust(-count);
                    super::ex_cmds_retired::foldUpdate(
                        *super::ranges::window(),
                        (*super::slot_at::<Position>(
                            *super::ranges::buffer(),
                            native::offsets(),
                            0,
                        ))
                        .line,
                        (*super::slot_at::<Position>(
                            *super::ranges::buffer(),
                            native::offsets(),
                            1,
                        ))
                        .line,
                    );
                } else {
                    count = (*super::slot_at::<Position>(
                        *super::ranges::buffer(),
                        native::offsets(),
                        1,
                    ))
                    .line
                        - (*super::slot_at::<Position>(
                            *super::ranges::buffer(),
                            native::offsets(),
                            0,
                        ))
                        .line
                        + 1;
                    (*cursor()).line = (*super::slot_at::<Position>(
                        *super::ranges::buffer(),
                        native::offsets(),
                        1,
                    ))
                    .line;
                }
                crate::command::ex_docmd_retired::beginline(id(12));
                *super::buffer_commands::no_wait() -= 1;
                if i64::from(count) > *super::ex_cmds_retired::printing_native::report() {
                    if input {
                        let formatted = format!("{} lines filtered", i64::from(count));
                        let dst = core::slice::from_raw_parts_mut(
                            super::ex_cmds_retired::printing_native::message_buffer(),
                            super::ex_cmds_retired::MSG_BUF_LEN,
                        );
                        crate::message::copy_fixed_message(dst, formatted.as_bytes());
                        if crate::message::reovim_msg(
                            super::ex_cmds_retired::printing_native::message_buffer(),
                            0,
                        ) && reovim_base::editor_globals::msg_scroll() == 0
                        {
                            crate::message::reovim_set_keep_msg(
                                super::ex_cmds_retired::printing_native::message_buffer(),
                                0,
                            );
                        }
                    } else {
                        crate::message::reovim_msgmore(count);
                    }
                }
            } else {
                restore_cursor = true;
            }
        }
        if restore_cursor {
            *cursor() = saved_cursor;
            *super::buffer_commands::no_wait() -= 1;
            crate::message::reovim_wait_return(0);
        }
        *modifier = saved_modifiers;
        if *super::ranges::buffer() != original {
            *super::buffer_commands::no_wait() -= 1;
            shell_error(3, ptr::null());
        } else if *modifier & id(2) != 0 {
            *super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 0) =
                original_start;
            *super::slot_at::<Position>(*super::ranges::buffer(), native::offsets(), 1) =
                original_end;
        }
        if !itmp.is_null() {
            super::ex_cmds_retired::os_remove(itmp);
        }
        if !otmp.is_null() {
            super::ex_cmds_retired::os_remove(otmp);
        }
        reovim_xfree(itmp.cast());
        reovim_xfree(otmp.cast());
    }
}
/// Write `parts` sequentially into `out` (always NUL-terminating if `out` is non-empty),
/// truncating cleanly and returning the untruncated total byte length of `parts`.
pub(crate) fn bounded_write_slice(out: &mut [u8], parts: &[&[u8]]) -> usize {
    let mut full = 0;
    let mut written = 0;
    let capacity = out.len();
    for part in parts {
        full += part.len();
        let len = part.len().min(capacity.saturating_sub(written + 1));
        out[written..written + len].copy_from_slice(&part[..len]);
        written += len;
    }
    if capacity > 0 {
        out[written] = 0;
    }
    full
}

pub(crate) extern "C-unwind" fn reovim_ex_terminal(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let mut command = [0u8; 1024];
        let mods = &*native::modifiers();
        let len = if mods.tab > 0 || mods.split != 0 {
            let mut multiple = false;
            let len = super::ex_cmds_retired::add_win_cmd_modifiers(
                command.as_mut_ptr(),
                mods,
                &mut multiple,
            );
            assert!(len < command.len());
            let added = bounded_write_slice(&mut command[len..], &[b" new"]);
            assert!(added > 0);
            len + added
        } else {
            bounded_write_slice(
                &mut command,
                &[b"enew", if (*e).forceit != 0 { b"!" } else { b"" }],
            )
        };
        assert!(len < command.len());
        if *(*e).arg != 0 {
            let escaped =
                super::ex_docmd_retired::vim_strsave_escaped((*e).arg, c"\"\\".as_ptr().cast());
            bounded_write_slice(
                &mut command[len..],
                &[
                    b" | call jobstart(\"",
                    CStr::from_ptr(escaped.cast()).to_bytes(),
                    b"\",{'term':v:true})",
                ],
            );
            reovim_xfree(escaped.cast());
        } else {
            if **sub::shell() == 0 {
                shell_error(4, ptr::null());
                return;
            }
            let argv = super::ex_cmds_retired::shell_build_argv(ptr::null(), ptr::null());
            let mut arg = argv;
            let mut shell = [0u8; 512];
            while !(*arg).is_null() {
                let escaped =
                    super::ex_docmd_retired::vim_strsave_escaped(*arg, c"\"\\".as_ptr().cast());
                let mut temporary = [0u8; 512];
                bounded_write_slice(
                    &mut temporary,
                    &[b",\"", CStr::from_ptr(escaped.cast()).to_bytes(), b"\""],
                );
                reovim_xfree(escaped.cast());
                let used =
                    CStr::from_bytes_until_nul(&shell).map_or(shell.len(), |s| s.to_bytes().len());
                let temp_bytes =
                    CStr::from_bytes_until_nul(&temporary).map_or(&temporary[..], |s| s.to_bytes());
                bounded_write_slice(&mut shell[used..], &[temp_bytes]);
                arg = arg.add(1);
            }
            super::ex_cmds_retired::shell_free_argv(argv);
            let shell_tail =
                CStr::from_bytes_until_nul(&shell[1..]).map_or(&shell[1..], |s| s.to_bytes());
            bounded_write_slice(
                &mut command[len..],
                &[b" | call jobstart([", shell_tail, b"], {'term':v:true})"],
            );
        }
        crate::command::ex_docmd_retired::do_cmdline_cmd(command.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::{bounded_write_slice, expand_bang_command, wrap_shell_quote_cstr};

    #[test]
    fn bounded_write_slice_concatenates_truncates_and_nul_terminates() {
        let mut buf = [0xAAu8; 16];
        let full = bounded_write_slice(&mut buf, &[b"enew", b"!"]);
        assert_eq!(full, 5);
        assert_eq!(&buf[..6], b"enew!\0");

        let mut small = [0xAAu8; 6];
        let full = bounded_write_slice(&mut small, &[b"abc", b"defgh"]);
        assert_eq!(full, 8);
        assert_eq!(&small, b"abcde\0");

        let mut empty = [];
        assert_eq!(bounded_write_slice(&mut empty, &[b"hi"]), 2);
    }

    #[test]
    fn expand_bang_command_handles_previous_and_escaped_bangs() {
        assert_eq!(
            expand_bang_command(b"echo hi", None, false),
            Some(b"echo hi".to_vec())
        );
        assert_eq!(expand_bang_command(b"!", None, false), None);
        assert_eq!(expand_bang_command(b"foo", None, true), None);
        assert_eq!(
            expand_bang_command(b" && !", Some(b"ls"), true),
            Some(b"ls && ls".to_vec())
        );
        assert_eq!(
            expand_bang_command(b"echo \\!ok !", Some(b"done"), false),
            Some(b"echo !ok done".to_vec())
        );
        assert_eq!(wrap_shell_quote_cstr(b"echo hi", b"\""), b"\"echo hi\"\0");
    }
}
