//! Shell, bang expansion, filter and terminal-command controllers.
use super::{
    buffer_commands::reovim_cmd_autowrite_all,
    dispatch::NativeModifiers,
    operations::cursor,
    printing::PrintingHost,
    ranges::{Exarg, lines, read},
    substitution::{SubstitutionHost, reovim_filter_command, reovim_filter_has_previous},
    write_commands::reovim_write_secure,
    write_controller::WriteControllerHost,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    garray::string_len,
    text::reovim_text_skipwhite,
    value::mbyte::Position,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
#[repr(C)]
pub struct ShellControllerHost {
    pub write: *const WriteControllerHost,
    pub printing: *const PrintingHost,
    pub substitution: *const SubstitutionHost,
    pub modifiers: *mut NativeModifiers,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub bang_redo: *mut bool,
    pub warning: *const i32,
    pub autocmd_busy: *const bool,
    pub message_silent: *const i32,
    pub message_row: *mut i32,
    pub message_col: *mut i32,
    pub did_timestamps: *mut bool,
    pub need_timestamps: *mut bool,
    pub temp_files: *const i32,
}
unsafe fn shell_error(kind: i32, text: *const u8) {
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
unsafe fn id(h: &ShellControllerHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &ShellControllerHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn allocation(h: &ShellControllerHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*(*h.printing).range).lookup).arguments).allocation }
}
unsafe fn has(text: *const u8, c: u8) -> bool {
    unsafe {
        let mut text = text;
        while *text != 0 {
            if *text == c {
                return true;
            }
            text = text.add(1);
        }
        false
    }
}
/// # Safety
/// Shell callbacks retain command borrowing and live message/autocommand state.
pub(crate) unsafe extern "C-unwind" fn reovim_do_shell(
    cmd: *mut u8,
    flags: i32,
    host: *const ShellControllerHost,
) {
    unsafe {
        let h = &*host;
        let w = &*(*h.write).write;
        let p = &*h.printing;
        let r = &*p.range;
        let _b = &*w.buffers;
        let msg_host = (*crate::host_tables::ui()).messages;
        if reovim_write_secure(w) {
            crate::message::reovim_msg_end(msg_host);
            return;
        }
        crate::message::msg_putchar(13);
        crate::message::msg_putchar(10);
        if *h.warning != 0 && !*h.autocmd_busy && *h.message_silent == 0 {
            let mut buffer = *r.first_buffer;
            while !buffer.is_null() {
                if super::ex_cmds_retired::bufIsChanged(buffer) {
                    crate::message::reovim_msg_puts(
                        c"[No write since last change]\n".as_ptr().cast(),
                        msg_host,
                    );
                    break;
                }
                buffer = read(buffer, 0, r);
            }
        }
        super::ex_cmds_retired::ui_cursor_goto(*h.message_row, *h.message_col);
        crate::os_shell::reovim_call_shell(cmd, flags, ptr::null_mut());
        if *h.message_silent == 0 {
            *p.did_out = true;
        }
        *h.did_timestamps = false;
        *h.need_timestamps = true;
        *h.message_row = *p.rows - 1;
        *h.message_col = 0;
        crate::autocmd::apply_autocmds(id(h, 0), ptr::null(), ptr::null(), false, *r.buffer);
    }
}
/// # Safety
/// Command expansion retains Native allocator ownership and scans escaped bang bytes in order; filter callbacks may recurse.
pub(crate) unsafe extern "C-unwind" fn reovim_do_bang(
    addresses: i32,
    e: *mut Exarg,
    force: bool,
    input: bool,
    output: bool,
    host: *const ShellControllerHost,
) {
    unsafe {
        let h = &*host;
        let wc = &*h.write;
        let w = &*wc.write;
        let n = &*wc.normal;
        let _f = &*n.filename;
        let p = &*h.printing;
        let r = &*p.range;
        let s = &*h.substitution;
        let alloc = allocation(h);
        let first = (*e).line1;
        let last = (*e).line2;
        let mut command: *mut u8 = ptr::null_mut();
        let mut free = false;
        let scroll = *n.scroll;
        if reovim_write_secure(w) {
            return;
        }
        if addresses == 0 {
            *n.scroll = 0;
            reovim_cmd_autowrite_all(w.buffers);
            *n.scroll = scroll;
        }
        let mut previous = force;
        let mut tail = reovim_text_skipwhite((*e).arg);
        loop {
            let mut size = string_len(tail) + 1;
            if !command.is_null() {
                size += string_len(command);
            }
            if previous {
                if reovim_filter_has_previous(s) == 0 {
                    reovim_xfree(command.cast(), alloc);
                    return;
                }
                size += string_len(*s.previous);
            }
            let next = reovim_xmalloc(size, alloc).cast::<u8>();
            let mut used = 0;
            if !command.is_null() {
                let len = string_len(command);
                ptr::copy_nonoverlapping(command, next, len);
                used += len;
            }
            if previous {
                let len = string_len(*s.previous);
                ptr::copy_nonoverlapping(*s.previous, next.add(used), len);
                used += len;
            }
            let mut scan = next.add(used);
            ptr::copy_nonoverlapping(tail, scan, string_len(tail) + 1);
            reovim_xfree(command.cast(), alloc);
            command = next;
            tail = ptr::null_mut();
            while *scan != 0 {
                if *scan == b'!' {
                    if scan > command && *scan.sub(1) == b'\\' {
                        ptr::copy(scan, scan.sub(1), string_len(scan) + 1);
                    } else {
                        tail = scan.add(1);
                        *scan = 0;
                        previous = true;
                        break;
                    }
                }
                scan = scan.add(1);
            }
            if tail.is_null() {
                break;
            }
        }
        if string_len(command) > 0 {
            reovim_xfree((*s.previous).cast(), alloc);
            *s.previous = command;
        } else {
            free = true;
        }
        'bang: {
            if *h.bang_redo {
                if reovim_filter_has_previous(s) == 0 {
                    break 'bang;
                }
                let escaped = super::ex_docmd_retired::vim_strsave_escaped(
                    *s.previous,
                    c"%#".as_ptr().cast(),
                );
                super::ex_cmds_retired::AppendToRedobuffLit(escaped, -1);
                reovim_xfree(escaped.cast(), alloc);
                super::ex_cmds_retired::AppendToRedobuff(c"\n".as_ptr().cast());
                *h.bang_redo = false;
            }
            if **s.shell_quote != 0 {
                if free {
                    reovim_xfree(command.cast(), alloc);
                }
                let quote = *s.shell_quote;
                let len = string_len(*s.previous);
                let qlen = string_len(quote);
                command = reovim_xmalloc(len + 2 * qlen + 1, alloc).cast::<u8>();
                ptr::copy_nonoverlapping(quote, command, qlen);
                ptr::copy_nonoverlapping(*s.previous, command.add(qlen), len);
                ptr::copy_nonoverlapping(quote, command.add(qlen + len), qlen + 1);
                free = true;
            }
            if addresses == 0 {
                let msg_host = (*crate::host_tables::ui()).messages;
                crate::message::reovim_msg_start(msg_host);
                crate::message::reovim_msg_ext_set_kind(c"shell_cmd".as_ptr().cast(), msg_host);
                crate::message::msg_putchar(58);
                crate::message::msg_putchar(33);
                crate::message::reovim_msg_outtrans(command, 0, false, msg_host);
                crate::message::reovim_msg_clr_eos(msg_host);
                super::ex_cmds_retired::ui_cursor_goto(*h.message_row, *h.message_col);
                reovim_do_shell(command, 0, h);
            } else {
                reovim_do_filter(first, last, e, command, input, output, h);
                crate::autocmd::apply_autocmds(
                    id(h, 1),
                    ptr::null(),
                    ptr::null(),
                    false,
                    *r.buffer,
                );
            }
        }
        if free {
            reovim_xfree(command.cast(), alloc);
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
    host: *const ShellControllerHost,
) {
    unsafe {
        let h = &*host;
        let wc = &*h.write;
        let w = &*wc.write;
        let b = &*w.buffers;
        let n = &*wc.normal;
        let p = &*h.printing;
        let r = &*p.range;
        let s = &*h.substitution;
        let alloc = allocation(h);
        let mut itmp = ptr::null_mut();
        let mut otmp = ptr::null_mut();
        let original = *r.buffer;
        let mut shell_flags = 0;
        let original_start = *field::<Position>(*r.buffer, 0, h);
        let original_end = *field::<Position>(*r.buffer, 1, h);
        let temp = *h.temp_files;
        if *cmd == 0 {
            return;
        }
        let modifier = ptr::addr_of_mut!((*h.modifiers).flags);
        let saved_modifiers = *modifier;
        *modifier &= !id(h, 2);
        let saved_cursor = *cursor(&*p.operations);
        let mut count = last - first + 1;
        (*cursor(&*p.operations)).line = first;
        (*cursor(&*p.operations)).col = 0;
        super::ex_cmds_retired::changed_line_abv_curs();
        super::ex_cmds_retired::invalidate_botline_win(*r.window);
        let mut restore_cursor = false;
        'filter: {
            if output {
                shell_flags |= id(h, 3);
            }
            if !input && output && temp == 0 {
                shell_flags |= id(h, 4);
                (*cursor(&*p.operations)).line = last;
            } else if input && !output && temp == 0 {
                shell_flags |= id(h, 5);
                (*field::<Position>(*r.buffer, 0, h)).line = first;
                (*field::<Position>(*r.buffer, 1, h)).line = last;
            } else if input && output && temp == 0 {
                shell_flags |= id(h, 4) | id(h, 5);
                (*field::<Position>(*r.buffer, 0, h)).line = first;
                (*field::<Position>(*r.buffer, 1, h)).line = last;
                (*cursor(&*p.operations)).line = last;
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
            *b.no_wait += 1;
            if !itmp.is_null()
                && super::ex_cmds_retired::buf_write(
                    *r.buffer,
                    itmp,
                    ptr::null_mut(),
                    first,
                    last,
                    e,
                    false,
                    false,
                    false,
                    true,
                ) == 0
            {
                if !*(*crate::host_tables::ui()).extensions.add(4) {
                    crate::message::msg_putchar(10);
                }
                *b.no_wait -= 1;
                if !crate::ex_eval::aborting() {
                    shell_error(1, itmp);
                }
                break 'filter;
            }
            if *r.buffer != original {
                break 'filter;
            }
            if !output {
                crate::message::msg_putchar(10);
            }
            let command = reovim_filter_command(cmd, itmp, otmp, input, s);
            super::ex_cmds_retired::ui_cursor_goto(*p.rows - 1, 0);
            let change = crate::host_tables::storage_change();
            if output {
                if crate::storage::undo::reovim_undo_save_current(last, last + 1, (*change).undo)
                    == 0
                {
                    reovim_xfree(command.cast(), alloc);
                    restore_cursor = true;
                    break 'filter;
                }
                crate::screen::reovim_redraw_curbuf_later(id(h, 6), crate::host_tables::screen());
            }
            let mut read_count = lines(r);
            crate::os_shell::reovim_call_shell(command, id(h, 7) | shell_flags, ptr::null_mut());
            reovim_xfree(command.cast(), alloc);
            *h.did_timestamps = false;
            *h.need_timestamps = true;
            crate::input::os::os_breakcheck();
            *(*p.operations).interrupted = false;
            if output {
                if !otmp.is_null() {
                    if super::ex_cmds_retired::readfile(
                        otmp,
                        ptr::null_mut(),
                        last,
                        0,
                        i32::MAX,
                        e,
                        id(h, 8),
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
                    if *r.buffer != original {
                        break 'filter;
                    }
                }
                read_count = lines(r) - read_count;
                if shell_flags & id(h, 4) != 0 {
                    (*field::<Position>(*r.buffer, 0, h)).line = last + 1;
                    (*field::<Position>(*r.buffer, 1, h)).line = (*cursor(&*p.operations)).line;
                    crate::storage::change::reovim_change_line_marks(
                        last, read_count, false, change,
                    );
                }
                if input {
                    if *modifier & id(h, 9) != 0 || !has(*wc.cpoptions, id(h, 10) as u8) {
                        if read_count >= count {
                            super::ex_cmds_retired::mark_adjust(first, last, count, 0, id(h, 11));
                        } else {
                            super::ex_cmds_retired::mark_adjust(
                                first,
                                first + read_count - 1,
                                count,
                                0,
                                id(h, 11),
                            );
                            super::ex_cmds_retired::mark_adjust(
                                first + read_count,
                                last,
                                i32::MAX,
                                0,
                                id(h, 11),
                            );
                        }
                    }
                    (*cursor(&*p.operations)).line = first;
                    crate::storage::change::reovim_change_delete_lines(count, true, change);
                    (*field::<Position>(*r.buffer, 0, h)).line -= count;
                    (*field::<Position>(*r.buffer, 1, h)).line -= count;
                    super::ex_cmds_retired::write_lnum_adjust(-count);
                    super::ex_cmds_retired::foldUpdate(
                        *r.window,
                        (*field::<Position>(*r.buffer, 0, h)).line,
                        (*field::<Position>(*r.buffer, 1, h)).line,
                    );
                } else {
                    count = (*field::<Position>(*r.buffer, 1, h)).line
                        - (*field::<Position>(*r.buffer, 0, h)).line
                        + 1;
                    (*cursor(&*p.operations)).line = (*field::<Position>(*r.buffer, 1, h)).line;
                }
                ((*p.operations).begin)(id(h, 12));
                *b.no_wait -= 1;
                if i64::from(count) > *p.report {
                    let msg_host = (*crate::host_tables::ui()).messages;
                    if input {
                        let formatted = format!("{} lines filtered", i64::from(count));
                        let dst =
                            core::slice::from_raw_parts_mut(p.message_buffer, p.message_capacity);
                        crate::message::copy_fixed_message(dst, formatted.as_bytes());
                        if crate::message::reovim_msg(p.message_buffer, 0, msg_host)
                            && *n.scroll == 0
                        {
                            crate::message::reovim_set_keep_msg(p.message_buffer, 0, msg_host);
                        }
                    } else {
                        crate::message::reovim_msgmore(count, msg_host);
                    }
                }
            } else {
                restore_cursor = true;
            }
        }
        if restore_cursor {
            *cursor(&*p.operations) = saved_cursor;
            *b.no_wait -= 1;
            crate::message::reovim_wait_return(0, (*crate::host_tables::ui()).messages);
        }
        *modifier = saved_modifiers;
        if *r.buffer != original {
            *b.no_wait -= 1;
            shell_error(3, ptr::null());
        } else if *modifier & id(h, 2) != 0 {
            *field::<Position>(*r.buffer, 0, h) = original_start;
            *field::<Position>(*r.buffer, 1, h) = original_end;
        }
        if !itmp.is_null() {
            super::ex_cmds_retired::os_remove(itmp);
        }
        if !otmp.is_null() {
            super::ex_cmds_retired::os_remove(otmp);
        }
        reovim_xfree(itmp.cast(), alloc);
        reovim_xfree(otmp.cast(), alloc);
    }
}
unsafe fn bounded_write(out: *mut u8, capacity: usize, parts: &[&[u8]]) -> usize {
    unsafe {
        let mut full = 0;
        let mut written = 0;
        for part in parts {
            full += part.len();
            let len = part.len().min(capacity.saturating_sub(written + 1));
            ptr::copy_nonoverlapping(part.as_ptr(), out.add(written), len);
            written += len;
        }
        if capacity > 0 {
            *out.add(written) = 0;
        }
        full
    }
}
/// # Safety
/// Command and argv are NUL terminated; fixed-size formatting preserves Native truncation before synchronous execution.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_terminal(
    e: *mut Exarg,
    host: *const ShellControllerHost,
) {
    unsafe {
        let h = &*host;
        let n = &*(*h.write).normal;
        let _f = &*n.filename;
        let p = &*h.printing;
        let alloc = allocation(h);
        let mut command = [0u8; 1024];
        let mods = &*h.modifiers;
        let len = if mods.tab > 0 || mods.split != 0 {
            let mut multiple = false;
            let len = super::ex_cmds_retired::add_win_cmd_modifiers(
                command.as_mut_ptr(),
                mods,
                &mut multiple,
            );
            assert!(len < command.len());
            let added = bounded_write(
                command.as_mut_ptr().add(len),
                command.len() - len,
                &[b" new"],
            );
            assert!(added > 0);
            len + added
        } else {
            bounded_write(
                command.as_mut_ptr(),
                command.len(),
                &[b"enew", if (*e).forceit != 0 { b"!" } else { b"" }],
            )
        };
        assert!(len < command.len());
        if *(*e).arg != 0 {
            let escaped =
                super::ex_docmd_retired::vim_strsave_escaped((*e).arg, c"\"\\".as_ptr().cast());
            bounded_write(
                command.as_mut_ptr().add(len),
                command.len() - len,
                &[
                    b" | call jobstart(\"",
                    CStr::from_ptr(escaped.cast()).to_bytes(),
                    b"\",{'term':v:true})",
                ],
            );
            reovim_xfree(escaped.cast(), alloc);
        } else {
            if **(*h.substitution).shell == 0 {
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
                bounded_write(
                    temporary.as_mut_ptr(),
                    temporary.len(),
                    &[b",\"", CStr::from_ptr(escaped.cast()).to_bytes(), b"\""],
                );
                reovim_xfree(escaped.cast(), alloc);
                let used = string_len(shell.as_ptr());
                bounded_write(
                    shell.as_mut_ptr().add(used),
                    shell.len() - used,
                    &[CStr::from_ptr(temporary.as_ptr().cast()).to_bytes()],
                );
                arg = arg.add(1);
            }
            super::ex_cmds_retired::shell_free_argv(argv);
            bounded_write(
                command.as_mut_ptr().add(len),
                command.len() - len,
                &[
                    b" | call jobstart([",
                    CStr::from_ptr(shell.as_ptr().add(1).cast()).to_bytes(),
                    b"], {'term':v:true})",
                ],
            );
        }
        ((*p.navigation).command)(command.as_ptr());
    }
}

crate::foundations::layout!(
    reovim_shell_controller_host_layout,
    ShellControllerHost {
        write,
        printing,
        substitution,
        modifiers,
        offsets,
        ids,
        bang_redo,
        warning,
        autocmd_busy,
        message_silent,
        message_row,
        message_col,
        did_timestamps,
        need_timestamps,
        temp_files
    }
);
