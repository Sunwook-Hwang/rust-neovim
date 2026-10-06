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
    pub start: unsafe extern "C-unwind" fn(),
    pub kind: unsafe extern "C" fn(*const u8),
    pub putchar: unsafe extern "C-unwind" fn(i32),
    pub outtrans: unsafe extern "C-unwind" fn(*const u8, i32, bool) -> i32,
    pub clear: unsafe extern "C-unwind" fn(),
    pub cursor_goto: unsafe extern "C" fn(i32, i32),
    pub shell: unsafe extern "C-unwind" fn(*mut u8, i32, *mut u8) -> i32,
    pub redo_literal: unsafe extern "C" fn(*const u8, i32),
    pub redo: unsafe extern "C" fn(*const u8),
    pub puts: unsafe extern "C-unwind" fn(*const u8),
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
    pub tempname: unsafe extern "C" fn() -> *mut u8,
    pub invalidate_bottom: unsafe extern "C" fn(*mut c_void),
    pub ui_messages: unsafe extern "C" fn() -> bool,
    pub redraw_buffer: unsafe extern "C" fn(i32),
    pub breakcheck: unsafe extern "C-unwind" fn(),
    pub readfile:
        unsafe extern "C-unwind" fn(*mut u8, *mut u8, i32, i32, i32, *mut Exarg, i32, bool) -> i32,
    pub appended_mark: unsafe extern "C-unwind" fn(i32, i32),
    pub adjust: unsafe extern "C-unwind" fn(i32, i32, i32, i32, i32),
    pub delete_lines: unsafe extern "C-unwind" fn(i32, bool),
    pub write_adjust: unsafe extern "C" fn(i32),
    pub fold_update: unsafe extern "C-unwind" fn(*mut c_void, i32, i32),
    pub format_filtered: unsafe extern "C" fn(*mut u8, usize, i64),
    pub wait_return: unsafe extern "C-unwind" fn(i32),
    pub remove: unsafe extern "C" fn(*const u8) -> i32,
    pub window_modifiers: unsafe extern "C" fn(*mut u8, *const NativeModifiers, *mut bool) -> usize,
    pub shell_argv: unsafe extern "C" fn(*const u8, *const u8) -> *mut *mut u8,
    pub free_argv: unsafe extern "C" fn(*mut *mut u8),
    pub warning_text: unsafe extern "C" fn() -> *const u8,
    pub message_end: unsafe extern "C-unwind" fn() -> bool,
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_shell(
    cmd: *mut u8,
    flags: i32,
    host: *const ShellControllerHost,
) {
    unsafe {
        let h = &*host;
        let w = &*(*h.write).write;
        let p = &*h.printing;
        let r = &*p.range;
        let b = &*w.buffers;
        if reovim_write_secure(w) {
            (h.message_end)();
            return;
        }
        (h.putchar)(13);
        (h.putchar)(10);
        if *h.warning != 0 && !*h.autocmd_busy && *h.message_silent == 0 {
            let mut buffer = *r.first_buffer;
            while !buffer.is_null() {
                if (b.changed)(buffer) {
                    (h.puts)((h.warning_text)());
                    break;
                }
                buffer = read(buffer, 0, r);
            }
        }
        (h.cursor_goto)(*h.message_row, *h.message_col);
        (h.shell)(cmd, flags, ptr::null_mut());
        if *h.message_silent == 0 {
            *p.did_out = true;
        }
        *h.did_timestamps = false;
        *h.need_timestamps = true;
        *h.message_row = *p.rows - 1;
        *h.message_col = 0;
        (w.autocmd)(id(h, 0), ptr::null_mut(), ptr::null_mut(), false, *r.buffer);
    }
}
/// # Safety
/// Command expansion retains Native allocator ownership and scans escaped bang bytes in order; filter callbacks may recurse.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_bang(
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
        let f = &*n.filename;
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
                let escaped = (f.escaped)(*s.previous, c"%#".as_ptr().cast());
                (h.redo_literal)(escaped, -1);
                reovim_xfree(escaped.cast(), alloc);
                (h.redo)(c"\n".as_ptr().cast());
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
                (h.start)();
                (h.kind)(c"shell_cmd".as_ptr().cast());
                (h.putchar)(58);
                (h.putchar)(33);
                (h.outtrans)(command, 0, false);
                (h.clear)();
                (h.cursor_goto)(*h.message_row, *h.message_col);
                reovim_do_shell(command, 0, h);
            } else {
                reovim_do_filter(first, last, e, command, input, output, h);
                (w.autocmd)(id(h, 1), ptr::null_mut(), ptr::null_mut(), false, *r.buffer);
            }
        }
        if free {
            reovim_xfree(command.cast(), alloc);
        }
    }
}
/// # Safety
/// Filter file/pipe services may reenter or change current buffers; modifier/counter restoration follows Native branch ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_filter(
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
        (p.changed_above)();
        (h.invalidate_bottom)(*r.window);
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
                    itmp = (h.tempname)();
                    if itmp.is_null() {
                        (h.error)(0, ptr::null());
                        break 'filter;
                    }
                }
                if output {
                    otmp = (h.tempname)();
                    if otmp.is_null() {
                        (h.error)(0, ptr::null());
                        break 'filter;
                    }
                }
            }
            *b.no_wait += 1;
            if !itmp.is_null()
                && (b.write_buffer)(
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
                if !(h.ui_messages)() {
                    (h.putchar)(10);
                }
                *b.no_wait -= 1;
                if !(w.aborting)() {
                    (h.error)(1, itmp);
                }
                break 'filter;
            }
            if *r.buffer != original {
                break 'filter;
            }
            if !output {
                (h.putchar)(10);
            }
            let command = reovim_filter_command(cmd, itmp, otmp, input, s);
            (h.cursor_goto)(*p.rows - 1, 0);
            if output {
                if (p.save)(last, last + 1) == 0 {
                    reovim_xfree(command.cast(), alloc);
                    restore_cursor = true;
                    break 'filter;
                }
                (h.redraw_buffer)(id(h, 6));
            }
            let mut read_count = lines(r);
            (h.shell)(command, id(h, 7) | shell_flags, ptr::null_mut());
            reovim_xfree(command.cast(), alloc);
            *h.did_timestamps = false;
            *h.need_timestamps = true;
            (h.breakcheck)();
            *(*p.operations).interrupted = false;
            if output {
                if !otmp.is_null() {
                    if (h.readfile)(otmp, ptr::null_mut(), last, 0, i32::MAX, e, id(h, 8), false)
                        != 1
                    {
                        if !(w.aborting)() {
                            (h.putchar)(10);
                            (h.error)(2, otmp);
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
                    (h.appended_mark)(last, read_count);
                }
                if input {
                    if *modifier & id(h, 9) != 0 || !has(*wc.cpoptions, id(h, 10) as u8) {
                        if read_count >= count {
                            (h.adjust)(first, last, count, 0, id(h, 11));
                        } else {
                            (h.adjust)(first, first + read_count - 1, count, 0, id(h, 11));
                            (h.adjust)(first + read_count, last, i32::MAX, 0, id(h, 11));
                        }
                    }
                    (*cursor(&*p.operations)).line = first;
                    (h.delete_lines)(count, true);
                    (*field::<Position>(*r.buffer, 0, h)).line -= count;
                    (*field::<Position>(*r.buffer, 1, h)).line -= count;
                    (h.write_adjust)(-count);
                    (h.fold_update)(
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
                    if input {
                        (h.format_filtered)(p.message_buffer, p.message_capacity, i64::from(count));
                        if (p.message)(p.message_buffer, 0) && *n.scroll == 0 {
                            (p.keep)(p.message_buffer, 0);
                        }
                    } else {
                        (p.more)(count);
                    }
                }
            } else {
                restore_cursor = true;
            }
        }
        if restore_cursor {
            *cursor(&*p.operations) = saved_cursor;
            *b.no_wait -= 1;
            (h.wait_return)(0);
        }
        *modifier = saved_modifiers;
        if *r.buffer != original {
            *b.no_wait -= 1;
            (h.error)(3, ptr::null());
        } else if *modifier & id(h, 2) != 0 {
            *field::<Position>(*r.buffer, 0, h) = original_start;
            *field::<Position>(*r.buffer, 1, h) = original_end;
        }
        if !itmp.is_null() {
            (h.remove)(itmp);
        }
        if !otmp.is_null() {
            (h.remove)(otmp);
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
        let f = &*n.filename;
        let p = &*h.printing;
        let alloc = allocation(h);
        let mut command = [0u8; 1024];
        let mods = &*h.modifiers;
        let len = if mods.tab > 0 || mods.split != 0 {
            let mut multiple = false;
            let len = (h.window_modifiers)(command.as_mut_ptr(), mods, &mut multiple);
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
            let escaped = (f.escaped)((*e).arg, c"\"\\".as_ptr().cast());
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
                (h.error)(4, ptr::null());
                return;
            }
            let argv = (h.shell_argv)(ptr::null(), ptr::null());
            let mut arg = argv;
            let mut shell = [0u8; 512];
            while !(*arg).is_null() {
                let escaped = (f.escaped)(*arg, c"\"\\".as_ptr().cast());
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
            (h.free_argv)(argv);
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
        temp_files,
        start,
        kind,
        putchar,
        outtrans,
        clear,
        cursor_goto,
        shell,
        redo_literal,
        redo,
        puts,
        error,
        tempname,
        invalidate_bottom,
        ui_messages,
        redraw_buffer,
        breakcheck,
        readfile,
        appended_mark,
        adjust,
        delete_lines,
        write_adjust,
        fold_update,
        format_filtered,
        wait_return,
        remove,
        window_modifiers,
        shell_argv,
        free_argv,
        warning_text,
        message_end
    }
);
