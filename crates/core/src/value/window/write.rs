// File conversion owns no editor storage; native write buffers stay borrowed.
#[repr(C)]
struct WriteBuffer {
    fd: i32,
    buffer: *mut u8,
    len: i32,
    flags: i32,
    first: i32,
    converted: *mut u8,
    capacity: usize,
    conversion_error: i32,
    error_line: i32,
    start_line: i32,
    iconv: *mut c_void,
}
const FIO_LATIN1: i32 = 0x01;
const FIO_UTF8: i32 = 0x02;
const FIO_UCS2: i32 = 0x04;
const FIO_UCS4: i32 = 0x08;
const FIO_UTF16: i32 = 0x10;
const FIO_ENDIAN_L: i32 = 0x80;
const FIO_NOCONVERT: i32 = 0x2000;
unsafe fn ucs2bytes(_h: &WindowHost, mut code: u32, destination: *mut *mut u8, flags: i32) -> bool {
    unsafe {
        let mut output = *destination;
        let little = flags & FIO_ENDIAN_L != 0;
        let mut error = false;
        if flags & FIO_UCS4 != 0 {
            let bytes = if little {
                code.to_le_bytes()
            } else {
                code.to_be_bytes()
            };
            ptr::copy_nonoverlapping(bytes.as_ptr(), output, 4);
            output = output.add(4);
        } else if flags & (FIO_UCS2 | FIO_UTF16) != 0 {
            if code >= 0x10000 {
                if flags & FIO_UTF16 != 0 {
                    code -= 0x10000;
                    error = code >= 0x100000;
                    let high = (((code >> 10) & 0x3ff) + 0xd800) as u16;
                    let bytes = if little {
                        high.to_le_bytes()
                    } else {
                        high.to_be_bytes()
                    };
                    ptr::copy_nonoverlapping(bytes.as_ptr(), output, 2);
                    output = output.add(2);
                    code = (code & 0x3ff) + 0xdc00;
                } else {
                    error = true;
                }
            }
            let word = code as u16;
            let bytes = if little {
                word.to_le_bytes()
            } else {
                word.to_be_bytes()
            };
            ptr::copy_nonoverlapping(bytes.as_ptr(), output, 2);
            output = output.add(2);
        } else {
            error = code >= 0x100;
            *output = if error { 0xbf } else { code as u8 };
            output = output.add(1);
        }
        *destination = output;
        error
    }
}
export!(reovim_ucs2bytes,ucs2bytes,(code:u32,destination:*mut *mut u8,flags:i32)->bool);
unsafe fn make_bom(h: &WindowHost, buffer: *mut u8, name: *mut u8) -> i32 {
    unsafe {
        let flags = (h.fio_flags)(name);
        if flags == FIO_LATIN1 || flags == 0 {
            return 0;
        }
        if flags == FIO_UTF8 {
            ptr::copy_nonoverlapping([0xef, 0xbb, 0xbf].as_ptr(), buffer, 3);
            return 3;
        }
        let mut end = buffer;
        ucs2bytes(h, 0xfeff, &mut end, flags);
        end.offset_from(buffer) as i32
    }
}
export!(reovim_make_bom,make_bom,(buffer:*mut u8,name:*mut u8)->i32);
unsafe fn buf_write_convert_with_iconv(
    h: &WindowHost,
    state: *mut c_void,
    buffer: *mut *mut u8,
    len: *mut i32,
) -> i32 {
    unsafe {
        let state = &mut *state.cast::<WriteBuffer>();
        let original = *len;
        let mut from = (*buffer).cast_const();
        let mut from_len = original as usize;
        let mut to_len = state.capacity;
        let mut to = state.converted;
        let mut incomplete = false;
        if state.first != 0 {
            (h.iconv_native)(
                state.iconv,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut to,
                &mut to_len,
                &mut incomplete,
            );
            if to.is_null() {
                to = state.converted;
                to_len = state.capacity;
            }
            state.first = 0;
        }
        if (h.iconv_native)(
            state.iconv,
            &mut from,
            &mut from_len,
            &mut to,
            &mut to_len,
            &mut incomplete,
        ) == usize::MAX
            && !incomplete
        {
            state.conversion_error = 1;
            return -1;
        }
        *buffer = state.converted;
        *len = to.offset_from(state.converted) as i32;
        original - from_len as i32
    }
}
export!(reovim_buf_write_convert_with_iconv,buf_write_convert_with_iconv,(state:*mut c_void,buffer:*mut *mut u8,len:*mut i32)->i32);
unsafe fn buf_write_convert(
    h: &WindowHost,
    state: *mut c_void,
    buffer: *mut *mut u8,
    len: *mut i32,
) -> i32 {
    unsafe {
        let state = &mut *state.cast::<WriteBuffer>();
        let flags = state.flags;
        let mut consumed = *len;
        if flags & (FIO_UCS4 | FIO_UTF16 | FIO_UCS2 | FIO_LATIN1) != 0 {
            let latin = flags & FIO_LATIN1 != 0;
            // The caller's buffer pointer and length cannot change inside the
            // loop; read them once instead of after every output store.
            let source = *buffer;
            let total = *len;
            let mut output = if latin { source } else { state.converted };
            consumed = 0;
            while consumed < total {
                let input = source.add(consumed as usize);
                let remaining = total - consumed;
                let byte = *input;
                let (size, code) = if byte < 0x80 {
                    (1, u32::from(byte))
                } else {
                    let size = crate::utf8::reovim_utf_ptr2len_len(input, remaining);
                    if size > remaining {
                        break;
                    }
                    let code = if size > 1 {
                        crate::utf8::reovim_utf_ptr2char(input) as u32
                    } else {
                        u32::from(byte)
                    };
                    (size, code)
                };
                if !latin {
                    let need =
                        if flags & FIO_UCS4 != 0 || (flags & FIO_UTF16 != 0 && code >= 0x10000) {
                            4
                        } else {
                            2
                        };
                    if output.offset_from(state.converted) as usize + need > state.capacity {
                        return 0;
                    }
                }
                if ucs2bytes(h, code, &mut output, flags) && state.conversion_error == 0 {
                    state.conversion_error = 1;
                    state.error_line = state.start_line;
                }
                if code == u32::from(b'\n') {
                    state.start_line = state.start_line.wrapping_add(1);
                }
                consumed += size;
            }
            if !latin {
                *buffer = state.converted;
            }
            *len = output.offset_from(*buffer) as i32;
        }
        if state.iconv as usize != usize::MAX {
            return buf_write_convert_with_iconv(h, ptr::from_mut(state).cast(), buffer, len);
        }
        consumed
    }
}
export!(reovim_buf_write_convert,buf_write_convert,(state:*mut c_void,buffer:*mut *mut u8,len:*mut i32)->i32);
unsafe fn buf_write_bytes(h: &WindowHost, state: *mut c_void) -> i32 {
    unsafe {
        let state = &mut *state.cast::<WriteBuffer>();
        let mut buffer = state.buffer;
        let mut len = state.len;
        let mut consumed = len;
        let mut remaining = 0;
        if state.flags & FIO_NOCONVERT == 0 {
            consumed = buf_write_convert(h, ptr::from_mut(state).cast(), &mut buffer, &mut len);
            if consumed < 0 {
                return 0;
            }
            remaining = state.len - consumed;
        }
        state.len = remaining;
        if state.fd >= 0 && (h.write_bytes_native)(state.fd, buffer, len as usize) < len {
            return 0;
        }
        if remaining > 0 {
            ptr::copy(
                state.buffer.add(consumed as usize),
                state.buffer,
                remaining as usize,
            );
        }
        1
    }
}
export!(reovim_buf_write_bytes,buf_write_bytes,(state:*mut c_void)->i32);

/// # Safety
/// `out` has room for `capacity` usize values, or is null at zero capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_write_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<WriteBuffer>(),
        core::mem::align_of::<WriteBuffer>(),
        core::mem::offset_of!(WriteBuffer, fd),
        core::mem::offset_of!(WriteBuffer, buffer),
        core::mem::offset_of!(WriteBuffer, len),
        core::mem::offset_of!(WriteBuffer, flags),
        core::mem::offset_of!(WriteBuffer, first),
        core::mem::offset_of!(WriteBuffer, converted),
        core::mem::offset_of!(WriteBuffer, capacity),
        core::mem::offset_of!(WriteBuffer, conversion_error),
        core::mem::offset_of!(WriteBuffer, error_line),
        core::mem::offset_of!(WriteBuffer, start_line),
        core::mem::offset_of!(WriteBuffer, iconv),
        core::mem::size_of::<WriteError>(),
        core::mem::align_of::<WriteError>(),
        core::mem::offset_of!(WriteError, number),
        core::mem::offset_of!(WriteError, message),
        core::mem::offset_of!(WriteError, argument),
        core::mem::offset_of!(WriteError, allocated),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}
#[repr(C)]
struct WriteError {
    number: *const u8,
    message: *mut u8,
    argument: i32,
    allocated: bool,
}
#[unsafe(no_mangle)]
extern "C" fn reovim_bufwrite_set_err_num(number: *const u8, message: *const u8) -> WriteError {
    WriteError {
        number,
        message: message.cast_mut(),
        argument: 0,
        allocated: false,
    }
}

#[unsafe(no_mangle)]
extern "C" fn reovim_bufwrite_set_err(message: *const u8) -> WriteError {
    reovim_bufwrite_set_err_num(ptr::null(), message)
}

#[unsafe(no_mangle)]
extern "C" fn reovim_bufwrite_set_err_arg(message: *const u8, argument: i32) -> WriteError {
    WriteError {
        argument,
        ..reovim_bufwrite_set_err(message)
    }
}

unsafe fn emit_err(h: &WindowHost, error: *mut c_void) {
    unsafe {
        let number = load::<*const u8>(error, core::mem::offset_of!(WriteError, number));
        let argument = load::<i32>(error, core::mem::offset_of!(WriteError, argument));
        let message = load::<*mut u8>(error, core::mem::offset_of!(WriteError, message));
        let kind = if !number.is_null() {
            i32::from(argument == 0)
        } else if argument != 0 {
            2
        } else {
            3
        };
        (h.emit_write_error)(kind, number, message, argument);
        if load::<bool>(error, core::mem::offset_of!(WriteError, allocated)) {
            ((*h.values).free)(message.cast());
        }
    }
}
export!(reovim_emit_err,emit_err,(error:*mut c_void)->());
#[allow(clippy::too_many_arguments)]
unsafe fn get_fileinfo_os(
    h: &WindowHost,
    filename: *mut u8,
    previous_info: *mut c_void,
    overwriting: bool,
    permissions: *mut i32,
    device: *mut bool,
    new_file: *mut bool,
    error: *mut c_void,
) -> i32 {
    unsafe {
        let kind = if filename.is_null() {
            h.node_other
        } else {
            (h.node_type)(filename) as u8 as i8 as i32
        };
        let mut error_kind = None;
        if kind == h.node_other {
            error_kind = Some(0);
        } else if kind == h.node_writable {
            *device = true;
            *new_file = true;
            *permissions = -1;
        } else {
            *permissions = (h.get_permissions)(filename);
            if *permissions < 0 {
                *new_file = true;
            } else if (h.is_directory)(filename) {
                error_kind = Some(1);
            }
            if error_kind.is_none() && overwriting {
                (h.file_info)(filename, previous_info);
            }
        }
        if let Some(kind) = error_kind {
            error
                .cast::<WriteError>()
                .write(reovim_bufwrite_set_err_num(
                    if kind == 0 { c"E503" } else { c"E502" }.as_ptr().cast(),
                    (h.write_error_message)(kind),
                ));
            return 0;
        }
        1
    }
}
export!(reovim_get_fileinfo_os,get_fileinfo_os,(filename:*mut u8,previous_info:*mut c_void,overwriting:bool,permissions:*mut i32,device:*mut bool,new_file:*mut bool,error:*mut c_void)->i32);
unsafe fn check_mtime(h: &WindowHost, buffer: *mut c_void, info: *mut c_void) -> i32 {
    unsafe {
        let seconds = load::<i64>(buffer, h.read_mtime);
        if seconds != 0 && (h.file_time_differs)(info, seconds, load(buffer, h.read_mtime_ns)) {
            *h.message_scroll = 1;
            *h.message_silent = 0;
            (h.write_changed_warning)();
            if (h.confirm_changed_write)() == i32::from(b'n') {
                return 0;
            }
            *h.message_scroll = 0;
        }
        1
    }
}
export!(reovim_check_mtime,check_mtime,(buffer:*mut c_void,info:*mut c_void)->i32);
unsafe fn buf_get_backup_name(
    h: &WindowHost,
    filename: *mut u8,
    directories: *mut *mut u8,
    no_dot: bool,
    extension: *mut u8,
) -> *mut u8 {
    unsafe {
        let length = (h.backup_option_part)(directories, h.io_buffer);
        let end = h.io_buffer.add(length);
        if **directories == 0 && !(h.is_directory)(h.io_buffer) {
            let mut failed = ptr::null_mut();
            let result = (h.mkdir_backup)(h.io_buffer, &mut failed);
            if result != 0 {
                (h.mkdir_backup_error)(failed, result);
                ((*h.values).free)(failed.cast());
            }
        }
        let mut backup = ptr::null_mut();
        if length > 1 && (h.after_path_separator)(h.io_buffer, end) && *end.sub(1) == *end.sub(2) {
            let name = (h.percent_swap_name)(h.io_buffer, end, filename);
            if !name.is_null() {
                backup = (h.modify_filename)(name, extension, no_dot);
                ((*h.values).free)(name.cast());
            }
        }
        if backup.is_null() {
            let root = (h.file_in_directory)(filename, h.io_buffer);
            if !root.is_null() {
                backup = (h.modify_filename)(root, extension, no_dot);
                ((*h.values).free)(root.cast());
            }
        }
        backup
    }
}
export!(reovim_buf_get_backup_name,buf_get_backup_name,(filename:*mut u8,directories:*mut *mut u8,no_dot:bool,extension:*mut u8)->*mut u8);

#[allow(clippy::too_many_arguments)]
unsafe fn get_fileinfo(
    h: &WindowHost,
    buffer: *mut c_void,
    filename: *mut u8,
    overwriting: bool,
    force: bool,
    previous_info: *mut c_void,
    permissions: *mut i32,
    device: *mut bool,
    new_file: *mut bool,
    readonly: *mut bool,
    error: *mut c_void,
) -> i32 {
    unsafe {
        if get_fileinfo_os(
            h,
            filename,
            previous_info,
            overwriting,
            permissions,
            device,
            new_file,
            error,
        ) == 0
        {
            return 0;
        }
        *readonly = false;
        if !*device && !*new_file {
            *readonly = !(h.file_is_writable)(filename);
            if !force && *readonly {
                let cpoption = CStr::from_ptr((*h.buffer_cpoptions).cast())
                    .to_bytes()
                    .contains(&b'W');
                error
                    .cast::<WriteError>()
                    .write(reovim_bufwrite_set_err_num(
                        if cpoption { c"E504" } else { c"E505" }.as_ptr().cast(),
                        (h.write_readonly_message)(cpoption),
                    ));
                return 0;
            }
            if overwriting && !force && check_mtime(h, buffer, previous_info) == 0 {
                return 0;
            }
        }
        1
    }
}
export!(reovim_get_fileinfo,get_fileinfo,(buffer:*mut c_void,filename:*mut u8,overwriting:bool,force:bool,previous_info:*mut c_void,permissions:*mut i32,device:*mut bool,new_file:*mut bool,readonly:*mut bool,error:*mut c_void)->i32);

#[allow(clippy::too_many_arguments)]
unsafe fn buf_write_do_post_autocmds(
    h: &WindowHost,
    buffer: *mut c_void,
    filename: *mut u8,
    args: *mut c_void,
    append: bool,
    filtering: bool,
    reset_changed: bool,
    whole: bool,
) {
    unsafe {
        *field::<i32>(*h.current_buf, h.buffer_noeol_line) = 0;
        let mut context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        (h.prep_buffer)(context.as_mut_ptr().cast(), buffer);
        let event = if append {
            h.event_fileappendpost
        } else if filtering {
            h.event_filterwritepost
        } else if reset_changed && whole {
            h.event_bufwritepost
        } else {
            h.event_filewritepost
        };
        (h.write_event)(
            event,
            if filtering && !append {
                ptr::null_mut()
            } else {
                filename
            },
            filename,
            *h.current_buf,
            args,
        );
        (h.restore_buffer)(context.as_mut_ptr().cast());
    }
}
export!(reovim_buf_write_do_post_autocmds,buf_write_do_post_autocmds,(buffer:*mut c_void,filename:*mut u8,args:*mut c_void,append:bool,filtering:bool,reset_changed:bool,whole:bool)->());

#[allow(clippy::too_many_arguments)]
unsafe fn buf_write_do_autocmds(
    h: &WindowHost,
    mut buffer: *mut c_void,
    filename: *mut *mut u8,
    short_name: *mut *mut u8,
    full_name: *mut *mut u8,
    start: i32,
    end: *mut i32,
    args: *mut c_void,
    append: bool,
    filtering: bool,
    reset_changed: bool,
    overwriting: bool,
    whole: bool,
    original_start: crate::value::mbyte::Position,
    original_end: crate::value::mbyte::Position,
) -> i32 {
    unsafe {
        let old_count = load::<i32>(buffer, h.buf_lines);
        let saved_scroll = *h.message_scroll;
        let empty_memline = load::<*mut c_void>(buffer, h.buffer_memfile).is_null();
        let name = *short_name;
        let full_alias = *full_name == load::<*mut u8>(buffer, h.buffer_full_name);
        let short_alias = name == load::<*mut u8>(buffer, h.buf_sfname);
        let filename_full_alias = *filename == load::<*mut u8>(buffer, h.buffer_full_name);
        let filename_short_alias = *filename == load::<*mut u8>(buffer, h.buf_sfname);
        let mut context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        (h.prep_buffer)(context.as_mut_ptr().cast(), buffer);
        let mut reference = BufferRef {
            buffer,
            number: load(buffer, h.buf_number),
            free_count: *(h.buffer_free_count)(),
        };
        let mut did_command = false;
        let mut nofile_error = false;
        if append {
            did_command = (h.write_event)(h.event_fileappendcmd, name, name, *h.current_buf, args);
            if !did_command {
                if overwriting && bt_nofilename(h, *h.current_buf) {
                    nofile_error = true;
                } else {
                    (h.write_event)(h.event_fileappendpre, name, name, *h.current_buf, args);
                }
            }
        } else if filtering {
            (h.write_event)(
                h.event_filterwritepre,
                ptr::null_mut(),
                name,
                *h.current_buf,
                args,
            );
        } else if reset_changed && whole {
            let was_changed = (h.buffer_changed)(*h.current_buf);
            did_command = (h.write_event)(h.event_bufwritecmd, name, name, *h.current_buf, args);
            if did_command {
                if was_changed && !(h.buffer_changed)(*h.current_buf) {
                    (h.write_undo_unchanged)(*h.current_buf);
                    (h.write_undo_save_number)(*h.current_buf);
                }
            } else if overwriting && bt_nofilename(h, *h.current_buf) {
                nofile_error = true;
            } else {
                (h.write_event)(h.event_bufwritepre, name, name, *h.current_buf, args);
            }
        } else {
            did_command = (h.write_event)(h.event_filewritecmd, name, name, *h.current_buf, args);
            if !did_command {
                if overwriting && bt_nofilename(h, *h.current_buf) {
                    nofile_error = true;
                } else {
                    (h.write_event)(h.event_filewritepre, name, name, *h.current_buf, args);
                }
            }
        }
        (h.restore_buffer)(context.as_mut_ptr().cast());
        if !bufref_valid(h, &mut reference) {
            buffer = ptr::null_mut();
        }
        if buffer.is_null()
            || (load::<*mut c_void>(buffer, h.buffer_memfile).is_null() && !empty_memline)
            || did_command
            || nofile_error
            || (h.script_aborting)()
        {
            if !buffer.is_null() && *h.command_flags & h.lock_marks_flag != 0 {
                *field::<crate::value::mbyte::Position>(buffer, h.buffer_operation_start) =
                    original_start;
                *field::<crate::value::mbyte::Position>(buffer, h.buffer_operation_end) =
                    original_end;
            }
            *h.no_wait_return -= 1;
            *h.message_scroll = saved_scroll;
            if nofile_error {
                (h.write_event_error)(0);
            }
            if nofile_error || (h.script_aborting)() {
                return 0;
            }
            if did_command {
                if buffer.is_null() {
                    return 1;
                }
                if overwriting {
                    (h.memline_timestamp)(buffer);
                    *field::<i32>(buffer, h.buffer_flags) &= if append {
                        !h.buffer_new_flag
                    } else {
                        !h.buffer_write_mask
                    };
                }
                if reset_changed
                    && load::<i32>(buffer, h.buffer_changed_flag) != 0
                    && !append
                    && (overwriting
                        || CStr::from_ptr((*h.buffer_cpoptions).cast())
                            .to_bytes()
                            .contains(&b'+'))
                {
                    return 0;
                }
                return 1;
            }
            if !(h.script_aborting)() {
                (h.write_event_error)(1);
            }
            return 0;
        }
        let count = load::<i32>(buffer, h.buf_lines);
        if count != old_count {
            if whole {
                *end = count;
            } else if count > old_count {
                *end += count - old_count;
            } else {
                *end -= old_count - count;
                if *end < start {
                    *h.no_wait_return -= 1;
                    *h.message_scroll = saved_scroll;
                    (h.write_event_error)(2);
                    return 0;
                }
            }
        }
        if full_alias {
            *full_name = load(buffer, h.buffer_full_name);
        }
        if short_alias {
            *short_name = load(buffer, h.buf_sfname);
        }
        if filename_full_alias {
            *filename = load(buffer, h.buffer_full_name);
        }
        if filename_short_alias {
            *filename = load(buffer, h.buf_sfname);
        }
        2
    }
}
export!(reovim_buf_write_do_autocmds,buf_write_do_autocmds,(buffer:*mut c_void,filename:*mut *mut u8,short_name:*mut *mut u8,full_name:*mut *mut u8,start:i32,end:*mut i32,args:*mut c_void,append:bool,filtering:bool,reset_changed:bool,overwriting:bool,whole:bool,original_start:crate::value::mbyte::Position,original_end:crate::value::mbyte::Position)->i32);

unsafe fn write_error(h: &WindowHost, error: *mut c_void, text: Option<&CStr>) {
    unsafe {
        let message = text.map_or(ptr::null(), |text| {
            ((*h.values).translate_text)(text.as_ptr().cast())
        });
        error
            .cast::<WriteError>()
            .write(reovim_bufwrite_set_err(message));
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn buf_write_make_backup(
    h: &WindowHost,
    filename: *mut u8,
    append: bool,
    old_info: *mut c_void,
    acl: *mut c_void,
    permissions: i32,
    backup_options: u32,
    readonly: bool,
    force: bool,
    copy: *mut bool,
    backup: *mut *mut u8,
    error: *mut c_void,
) -> i32 {
    unsafe {
        let mut storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
        let info = storage.as_mut_ptr().cast::<c_void>();
        if backup_options & h.backupcopy_yes != 0 || append {
            *copy = true;
        } else if backup_options & h.backupcopy_auto != 0 {
            if (h.file_hardlinks)(old_info) > 1
                || !(h.file_info_link)(filename, info)
                || !(h.file_info_same)(info, old_info)
            {
                *copy = true;
            } else {
                let directory_length = (h.title_path_tail)(filename).offset_from(filename) as usize;
                debug_assert!(directory_length < h.path_size);
                let mut temporary = Vec::<u8>::with_capacity(h.path_size);
                let temporary_name = temporary.as_mut_ptr();
                ptr::copy_nonoverlapping(filename, temporary_name, directory_length);
                *temporary_name.add(directory_length) = 0;
                let mut number = 4913;
                loop {
                    let digits = WindowDecimal::new(number);
                    fileinfo_append(
                        temporary_name.add(directory_length),
                        h.path_size - directory_length,
                        digits.digits(),
                    );
                    if !(h.file_info_link)(temporary_name, info) {
                        break;
                    }
                    number = number.wrapping_add(123);
                }
                let descriptor =
                    (h.open_file)(temporary_name, h.backup_probe_open_flags, permissions);
                if descriptor < 0 {
                    *copy = true;
                } else {
                    #[cfg(unix)]
                    {
                        (h.set_descriptor_owner)(
                            descriptor,
                            load(old_info, h.file_info_uid),
                            load(old_info, h.file_info_gid),
                        );
                        if !(h.file_info)(temporary_name, info)
                            || load::<u64>(info, h.file_info_uid)
                                != load::<u64>(old_info, h.file_info_uid)
                            || load::<u64>(info, h.file_info_gid)
                                != load::<u64>(old_info, h.file_info_gid)
                            || load::<u64>(info, h.file_info_mode) as i32 != permissions
                        {
                            *copy = true;
                        }
                    }
                    (h.close_file)(descriptor);
                    (h.remove_file)(temporary_name);
                }
            }
        }
        #[cfg(unix)]
        if backup_options & (h.backupcopy_break_symlink | h.backupcopy_break_hardlink) != 0 {
            let valid_link = (h.file_info_link)(filename, info);
            if backup_options & h.backupcopy_break_symlink != 0
                && valid_link
                && !(h.file_info_same)(info, old_info)
            {
                *copy = false;
            }
            if backup_options & h.backupcopy_break_hardlink != 0
                && (h.file_hardlinks)(old_info) > 1
                && (!valid_link || (h.file_info_same)(info, old_info))
            {
                *copy = false;
            }
        }
        let extension = if **h.backup_extension == 0 {
            c".bak".as_ptr().cast_mut().cast()
        } else {
            *h.backup_extension
        };
        let mut directories = *h.backup_directories;
        if *copy {
            let mut allocation_error = false;
            while *directories != 0 {
                *backup = buf_get_backup_name(h, filename, &mut directories, false, extension);
                if (*backup).is_null() {
                    allocation_error = true;
                    break;
                }
                let mut new_storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
                let new_info = new_storage.as_mut_ptr().cast::<c_void>();
                let mut valid_new_info = (h.file_info)(*backup, new_info);
                if valid_new_info {
                    if (h.file_info_same)(new_info, old_info) {
                        ((*h.values).free)((*backup).cast());
                        *backup = ptr::null_mut();
                    } else if *h.keep_backup == 0 {
                        let name_length = CStr::from_ptr((*backup).cast()).to_bytes().len();
                        let extension_length = CStr::from_ptr(extension.cast()).to_bytes().len();
                        let replace =
                            (*backup).add(name_length.saturating_sub(1 + extension_length));
                        *replace = b'z';
                        while *replace > b'a' && (h.file_info)(*backup, new_info) {
                            *replace -= 1;
                        }
                        if *replace == b'a' {
                            ((*h.values).free)((*backup).cast());
                            *backup = ptr::null_mut();
                        }
                    }
                }
                if !(*backup).is_null() {
                    (h.remove_file)(*backup);
                    if (h.copy_file)(filename, *backup) != 0 {
                        write_error(
                            h,
                            error,
                            Some(c"E509: Cannot create backup file (add ! to override)"),
                        );
                        ((*h.values).free)((*backup).cast());
                        *backup = ptr::null_mut();
                        continue;
                    }
                    (h.set_permissions)(*backup, permissions & 0o777);
                    #[cfg(unix)]
                    {
                        // A nonexistent backup has no initialized pre-copy stat. Query the created
                        // file before reading its group, rather than reading native uninitialized data.
                        if !valid_new_info {
                            valid_new_info = (h.file_info)(*backup, new_info);
                        }
                        if (!valid_new_info
                            || load::<u64>(new_info, h.file_info_gid)
                                != load::<u64>(old_info, h.file_info_gid))
                            && (h.set_file_owner)(
                                *backup,
                                u64::MAX,
                                load(old_info, h.file_info_gid),
                            ) != 0
                        {
                            (h.set_permissions)(
                                *backup,
                                (permissions & 0o707) | ((permissions & 0o7) << 3),
                            );
                        }
                        (h.set_file_times)(
                            *backup,
                            load::<i64>(old_info, h.file_info_access_seconds) as f64,
                            load::<i64>(old_info, h.file_info_modified_seconds) as f64,
                        );
                    }
                    (h.set_file_acl)(*backup, acl);
                    if h.has_file_xattr {
                        (h.copy_file_xattr)(filename, *backup);
                    }
                    write_error(h, error, None);
                    break;
                }
            }
            if (*backup).is_null() && (*error.cast::<WriteError>()).message.is_null() {
                write_error(
                    h,
                    error,
                    Some(c"E509: Cannot create backup file (add ! to override)"),
                );
            }
            if (allocation_error || !(*error.cast::<WriteError>()).message.is_null()) && !force {
                return 0;
            }
            write_error(h, error, None);
        } else {
            if readonly
                && CStr::from_ptr((*h.buffer_cpoptions).cast())
                    .to_bytes()
                    .contains(&b'W')
            {
                error
                    .cast::<WriteError>()
                    .write(reovim_bufwrite_set_err_num(
                        c"E504".as_ptr().cast(),
                        (h.write_readonly_message)(true),
                    ));
                return 0;
            }
            while *directories != 0 {
                *backup = buf_get_backup_name(h, filename, &mut directories, false, extension);
                if !(*backup).is_null() && *h.keep_backup == 0 && (h.file_exists)(*backup) {
                    let name_length = CStr::from_ptr((*backup).cast()).to_bytes().len();
                    let extension_length = CStr::from_ptr(extension.cast()).to_bytes().len();
                    let replace = (*backup).add(name_length.saturating_sub(1 + extension_length));
                    *replace = b'z';
                    while *replace > b'a' && (h.file_exists)(*backup) {
                        *replace -= 1;
                    }
                    if *replace == b'a' {
                        ((*h.values).free)((*backup).cast());
                        *backup = ptr::null_mut();
                    }
                }
                if !(*backup).is_null() {
                    if (h.rename_file)(filename, *backup) == 0 {
                        break;
                    }
                    ((*h.values).free)((*backup).cast());
                    *backup = ptr::null_mut();
                }
            }
            if (*backup).is_null() && !force {
                write_error(
                    h,
                    error,
                    Some(c"E510: Can't make backup file (add ! to override)"),
                );
                return 0;
            }
        }
        1
    }
}
export!(reovim_buf_write_make_backup,buf_write_make_backup,(filename:*mut u8,append:bool,old_info:*mut c_void,acl:*mut c_void,permissions:i32,backup_options:u32,readonly:bool,force:bool,copy:*mut bool,backup:*mut *mut u8,error:*mut c_void)->i32);

unsafe fn write_error_argument(h: &WindowHost, error: &mut WriteError, text: &CStr, argument: i32) {
    unsafe {
        let message = ((*h.values).translate_text)(text.as_ptr().cast());
        *error = reovim_bufwrite_set_err_arg(message, argument);
    }
}
unsafe fn restore_write_backup(
    h: &WindowHost,
    backup: *mut u8,
    copy: bool,
    destination: *mut u8,
    filename: *mut u8,
    new_file: bool,
    end: &mut i32,
) {
    unsafe {
        if !backup.is_null() && destination == filename {
            if copy {
                if !(h.file_exists)(filename) {
                    (h.rename_file)(backup, filename);
                }
                if (h.file_exists)(filename) {
                    (h.remove_file)(backup);
                }
            } else {
                (h.rename_file)(backup, filename);
            }
        }
        if !new_file && !(h.file_exists)(filename) {
            *end = 0;
        }
        if destination != filename {
            ((*h.values).free)(destination.cast());
        }
    }
}
unsafe fn write_message_append(h: &WindowHost, text: &CStr) {
    unsafe {
        let length = CStr::from_ptr(h.io_buffer.cast()).to_bytes().len();
        let translated = ((*h.values).translate_text)(text.as_ptr().cast());
        fileinfo_append(
            h.io_buffer.add(length),
            1025 - length,
            CStr::from_ptr(translated.cast()).to_bytes(),
        );
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn buf_write(
    h: &WindowHost,
    mut buffer: *mut c_void,
    mut filename: *mut u8,
    mut short_name: *mut u8,
    mut start: i32,
    mut end: i32,
    args: *mut c_void,
    append: bool,
    force: bool,
    reset_changed: bool,
    filtering: bool,
) -> i32 {
    unsafe {
        let mut status = 1;
        let saved_scroll = *h.message_scroll;
        let mut previous_interrupt = *h.buffer_interrupt;
        let whole = start == 1 && end == load::<i32>(buffer, h.buf_lines);
        let mut undo_file = false;
        let mut hash_context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        let hash_state = hash_context.as_mut_ptr().cast::<c_void>();
        let backup_options = (h.write_get_backup_options)(buffer);
        if filename.is_null() || *filename == 0 {
            return 0;
        }
        if load::<*mut c_void>(buffer, h.buffer_memfile).is_null() {
            (h.write_initial_error)(false);
            return 0;
        }
        if (h.write_check_secure)() {
            return 0;
        }
        if CStr::from_ptr(filename.cast()).to_bytes().len() >= h.path_size {
            (h.write_initial_error)(true);
            return 0;
        }
        let mut state = WriteBuffer {
            fd: -1,
            buffer: ptr::null_mut(),
            len: 0,
            flags: 0,
            first: 0,
            converted: ptr::null_mut(),
            capacity: 0,
            conversion_error: 0,
            error_line: 0,
            start_line: 0,
            iconv: usize::MAX as *mut c_void,
        };
        *h.ex_no_reprint = true;
        if load::<*mut u8>(buffer, h.buffer_full_name).is_null()
            && reset_changed
            && whole
            && buffer == *h.current_buf
            && !bt_nofilename(h, buffer)
            && !filtering
            && (!append
                || CStr::from_ptr((*h.buffer_cpoptions).cast())
                    .to_bytes()
                    .contains(&b'P'))
            && CStr::from_ptr((*h.buffer_cpoptions).cast())
                .to_bytes()
                .contains(&b'F')
        {
            if (h.write_set_filename)(filename, short_name) == 0 {
                return 0;
            }
            buffer = *h.current_buf;
        }
        if short_name.is_null() {
            short_name = filename;
        }
        let mut full_name = filename;
        #[cfg(unix)]
        {
            filename = short_name;
        }
        let original_name = load::<*mut u8>(buffer, h.buffer_full_name);
        let overwriting =
            !original_name.is_null() && (h.compare_filename)(full_name, original_name) == 0;
        *h.no_wait_return += 1;
        let original_start =
            load::<crate::value::mbyte::Position>(buffer, h.buffer_operation_start);
        let original_end = load::<crate::value::mbyte::Position>(buffer, h.buffer_operation_end);
        let start_position =
            field::<crate::value::mbyte::Position>(buffer, h.buffer_operation_start);
        (*start_position).line = start;
        (*start_position).col = 0;
        let end_position = field::<crate::value::mbyte::Position>(buffer, h.buffer_operation_end);
        (*end_position).line = end;
        (*end_position).col = 0;
        let event_status = buf_write_do_autocmds(
            h,
            buffer,
            &mut filename,
            &mut short_name,
            &mut full_name,
            start,
            &mut end,
            args,
            append,
            filtering,
            reset_changed,
            overwriting,
            whole,
            original_start,
            original_end,
        );
        if event_status != 2 {
            return event_status;
        }
        if *h.command_flags & h.lock_marks_flag != 0 {
            *field::<crate::value::mbyte::Position>(buffer, h.buffer_operation_start) =
                original_start;
            *field::<crate::value::mbyte::Position>(buffer, h.buffer_operation_end) = original_end;
        }
        *h.message_scroll =
            i32::from(!((h.write_shortmessage)(h.shortmess_overwrite_flag) && !*h.exiting));
        if !filtering {
            (h.write_busy_message)(buffer, if cfg!(unix) { filename } else { short_name });
        }
        *h.message_scroll = 0;
        let mut small_storage = core::mem::MaybeUninit::<[u8; 256]>::uninit();
        let small = small_storage.as_mut_ptr().cast::<u8>();
        let mut bytes = (h.write_try_malloc)(h.write_buffer_size as usize);
        let size = if bytes.is_null() {
            bytes = small;
            256
        } else {
            h.write_buffer_size
        };
        let mut error = reovim_bufwrite_set_err(ptr::null());
        let error_ptr = ptr::addr_of_mut!(error).cast::<c_void>();
        let mut permissions = 0;
        let (mut new_file, mut device, mut readonly) = (false, false, false);
        let (mut backup, mut free_encoding, mut acl) = (
            ptr::null_mut::<u8>(),
            ptr::null_mut::<u8>(),
            ptr::null_mut::<c_void>(),
        );
        // OS failures leave FileInfo partially untouched. Initialize storage, and snapshot any
        // existing destination before backup/ownership reads, including writes to a different file.
        let mut old_storage = core::mem::MaybeUninit::<[usize; 64]>::zeroed();
        let old_info = old_storage.as_mut_ptr().cast::<c_void>();
        let mut backup_copy = false;
        let mut destination = ptr::null_mut();
        let success = 'operation: {
            if get_fileinfo(
                h,
                buffer,
                filename,
                overwriting,
                force,
                old_info,
                &mut permissions,
                &mut device,
                &mut new_file,
                &mut readonly,
                error_ptr,
            ) == 0
            {
                break 'operation false;
            }
            if !new_file {
                if !overwriting && !device {
                    (h.file_info)(filename, old_info);
                }
                acl = (h.write_get_acl)(filename);
            }
            let mut do_backup =
                *h.write_backup_enabled != 0 || *h.keep_backup != 0 || **h.write_patch_mode != 0;
            if do_backup
                && **h.write_backup_skip != 0
                && (h.write_skip_file)(*h.write_backup_skip, short_name, full_name)
            {
                do_backup = false;
            }
            previous_interrupt = *h.buffer_interrupt;
            *h.buffer_interrupt.cast_mut() = false;
            *field::<bool>(buffer, h.buffer_saving) = true;
            if !(append && **h.write_patch_mode == 0)
                && !filtering
                && permissions >= 0
                && do_backup
                && buf_write_make_backup(
                    h,
                    filename,
                    append,
                    old_info,
                    acl,
                    permissions,
                    backup_options,
                    readonly,
                    force,
                    &mut backup_copy,
                    &mut backup,
                    error_ptr,
                ) == 0
            {
                status = 0;
                break 'operation false;
            }
            #[cfg(unix)]
            let mut made_writable = false;
            #[cfg(unix)]
            if force
                && permissions >= 0
                && permissions & 0o200 == 0
                && load::<u64>(old_info, h.file_info_uid) == (h.write_user_id)()
                && !CStr::from_ptr((*h.buffer_cpoptions).cast())
                    .to_bytes()
                    .contains(&b'W')
            {
                permissions |= 0o200;
                (h.set_permissions)(filename, permissions);
                made_writable = true;
            }
            if force
                && overwriting
                && !CStr::from_ptr((*h.buffer_cpoptions).cast())
                    .to_bytes()
                    .contains(&b'Z')
            {
                *field::<i32>(buffer, h.buffer_readonly) = 0;
                *h.need_title = true;
                (h.status_redraw_all)();
            }
            end = end.min(load(buffer, h.buf_lines));
            if load::<i32>(buffer, h.buffer_mlflags) & h.empty_ml_flag != 0 {
                start = end + 1;
            }
            if reset_changed && !new_file && overwriting && !(*h.exiting && !backup.is_null()) {
                let fsync = load::<i32>(buffer, h.cleanup_b_p_fs);
                (h.write_preserve)(
                    buffer,
                    if fsync >= 0 {
                        fsync
                    } else {
                        *h.write_fsync_enabled
                    } != 0,
                );
                if *h.buffer_interrupt {
                    write_error(
                        h,
                        error_ptr,
                        Some(CStr::from_ptr((h.write_error_text)(0).cast())),
                    );
                    restore_write_backup(
                        h,
                        backup,
                        backup_copy,
                        destination,
                        filename,
                        new_file,
                        &mut end,
                    );
                    break 'operation false;
                }
            }
            destination = filename;
            let encoding = if !args.is_null() && load::<i32>(args, h.write_ex_force_encoding) != 0 {
                let encoding =
                    load::<*mut u8>(args, h.ex_command_name)
                        .add(load::<i32>(args, h.write_ex_force_encoding) as usize);
                let canonical =
                    crate::value::mbyte::reovim_enc_canonize(encoding, (*h.marks_host).mbyte);
                free_encoding = canonical;
                canonical
            } else {
                load::<*mut u8>(buffer, h.cleanup_b_p_fenc)
            };
            let converted = (h.write_need_conversion)(encoding);
            let mut write_flags = 0;
            if converted {
                write_flags = (h.fio_flags)(encoding);
                if write_flags & (FIO_UCS2 | FIO_UCS4 | FIO_UTF16 | FIO_UTF8) != 0 {
                    state.capacity = size as usize
                        * if write_flags & (FIO_UCS2 | FIO_UTF16 | FIO_UTF8) != 0 {
                            2
                        } else {
                            4
                        };
                    state.converted = (h.write_try_malloc)(state.capacity);
                    if state.converted.is_null() {
                        end = 0;
                    }
                }
            }
            if converted && write_flags == 0 {
                state.iconv = crate::value::mbyte::reovim_my_iconv_open(
                    encoding,
                    c"utf-8".as_ptr().cast_mut().cast(),
                    (*h.marks_host).mbyte,
                );
                if state.iconv as usize != usize::MAX {
                    state.capacity = size as usize * h.write_iconv_multiplier;
                    state.converted = (h.write_try_malloc)(state.capacity);
                    if state.converted.is_null() {
                        end = 0;
                    }
                    state.first = 1;
                } else if **h.write_charconvert != 0 {
                    destination = (h.write_temporary_name)();
                    if destination.is_null() {
                        write_error(
                            h,
                            error_ptr,
                            Some(c"E214: Can't find temp file for writing"),
                        );
                        restore_write_backup(
                            h,
                            backup,
                            backup_copy,
                            destination,
                            filename,
                            new_file,
                            &mut end,
                        );
                        break 'operation false;
                    }
                }
            }
            let mut not_converted = false;
            if converted
                && write_flags == 0
                && state.iconv as usize == usize::MAX
                && destination == filename
            {
                if !force {
                    write_error(
                        h,
                        error_ptr,
                        Some(c"E213: Cannot convert (add ! to write without conversion)"),
                    );
                    restore_write_backup(
                        h,
                        backup,
                        backup_copy,
                        destination,
                        filename,
                        new_file,
                        &mut end,
                    );
                    break 'operation false;
                }
                not_converted = true;
            }
            let mut no_eol = false;
            let mut characters;
            let mut line;
            let mut file_format;
            let mut checking_conversion = true;
            let mut descriptor;
            loop {
                if !converted || do_backup {
                    checking_conversion = false;
                }
                if checking_conversion {
                    descriptor = -1;
                    state.fd = -1;
                } else {
                    let open_flags = h.write_open_base
                        | if append {
                            h.write_open_append | if force { h.write_open_create } else { 0 }
                        } else {
                            h.write_open_create | h.write_open_truncate
                        };
                    let mode = if permissions < 0 {
                        0o666
                    } else {
                        permissions & 0o777
                    };
                    loop {
                        descriptor = (h.open_file)(destination, open_flags, mode);
                        if descriptor >= 0 {
                            break;
                        }
                        if error.message.is_null() {
                            #[cfg(unix)]
                            {
                                let mut info_storage =
                                    core::mem::MaybeUninit::<[usize; 64]>::uninit();
                                let info = info_storage.as_mut_ptr().cast::<c_void>();
                                if (!new_file && (h.file_hardlinks)(old_info) > 1)
                                    || ((h.file_info_link)(filename, info)
                                        && !(h.file_info_same)(info, old_info))
                                {
                                    write_error(
                                        h,
                                        error_ptr,
                                        Some(c"E166: Can't open linked file for writing"),
                                    );
                                } else {
                                    write_error_argument(
                                        h,
                                        &mut error,
                                        c"E212: Can't open file for writing: %s",
                                        descriptor,
                                    );
                                    if force
                                        && !CStr::from_ptr((*h.buffer_cpoptions).cast())
                                            .to_bytes()
                                            .contains(&b'W')
                                        && permissions >= 0
                                    {
                                        if permissions & 0o200 == 0 {
                                            made_writable = true;
                                        }
                                        permissions |= 0o200;
                                        if load::<u64>(old_info, h.file_info_uid)
                                            != (h.write_user_id)()
                                            || load::<u64>(old_info, h.file_info_gid)
                                                != (h.write_group_id)()
                                        {
                                            permissions &= 0o777;
                                        }
                                        if !append {
                                            (h.remove_file)(destination);
                                        }
                                        continue;
                                    }
                                }
                            }
                            #[cfg(not(unix))]
                            {
                                write_error_argument(
                                    h,
                                    &mut error,
                                    c"E212: Can't open file for writing: %s",
                                    descriptor,
                                );
                                if force
                                    && !CStr::from_ptr((*h.buffer_cpoptions).cast())
                                        .to_bytes()
                                        .contains(&b'W')
                                    && permissions >= 0
                                {
                                    if !append {
                                        (h.remove_file)(destination);
                                    }
                                    continue;
                                }
                            }
                        }
                        restore_write_backup(
                            h,
                            backup,
                            backup_copy,
                            destination,
                            filename,
                            new_file,
                            &mut end,
                        );
                        break 'operation false;
                    }
                    state.fd = descriptor;
                }
                write_error(h, error_ptr, None);
                state.buffer = bytes;
                characters = 0i32;
                let forced_binary = if args.is_null() {
                    0
                } else {
                    load::<i32>(args, h.write_ex_force_binary)
                };
                let binary = if forced_binary != 0 {
                    i32::from(forced_binary == h.write_force_binary)
                } else {
                    load::<i32>(buffer, h.buffer_binary)
                };
                if load::<i32>(buffer, h.buffer_bom) != 0
                    && binary == 0
                    && (!append || permissions < 0)
                {
                    state.len = make_bom(h, bytes, encoding);
                    if state.len > 0 {
                        state.flags = FIO_NOCONVERT | write_flags;
                        if buf_write_bytes(h, ptr::addr_of_mut!(state).cast()) == 0 {
                            end = 0;
                        } else {
                            characters = characters.wrapping_add(state.len);
                        }
                    }
                }
                state.start_line = start;
                undo_file = load::<i32>(buffer, h.buffer_undofile) != 0
                    && overwriting
                    && !append
                    && !filtering
                    && reset_changed
                    && !checking_conversion;
                if undo_file {
                    (h.write_hash_start)(hash_state);
                }
                state.len = 0;
                state.flags = write_flags;
                file_format = (h.write_file_format)(buffer, args);
                let mut output = bytes;
                line = start;
                while line <= end {
                    let mut input = (h.get_buffer_line)(buffer, line);
                    if undo_file {
                        let length = CStr::from_ptr(input.cast()).to_bytes_with_nul().len();
                        (h.write_hash_update)(hash_state, input, length as u32 as usize);
                    }
                    while *input != 0 {
                        let byte = *input;
                        *output = if byte == b'\n' {
                            0
                        } else if byte == b'\r' && file_format == h.write_eol_mac {
                            b'\n'
                        } else {
                            byte
                        };
                        input = input.add(1);
                        output = output.add(1);
                        state.len += 1;
                        if state.len != size {
                            continue;
                        }
                        if buf_write_bytes(h, ptr::addr_of_mut!(state).cast()) == 0 {
                            end = 0;
                            break;
                        }
                        characters = characters.wrapping_add(size - state.len);
                        output = bytes.add(state.len as usize);
                        state.start_line = line;
                    }
                    if end == 0
                        || (line == end
                            && (binary != 0 || load::<i32>(buffer, h.buffer_fixeol) == 0)
                            && ((binary != 0 && line == load::<i32>(buffer, h.buffer_noeol_line))
                                || (line == load::<i32>(buffer, h.buf_lines)
                                    && load::<i32>(buffer, h.buffer_eol) == 0)))
                    {
                        line += 1;
                        no_eol = true;
                        break;
                    }
                    if file_format == h.write_eol_unix {
                        *output = b'\n';
                        output = output.add(1);
                    } else {
                        *output = b'\r';
                        output = output.add(1);
                        if file_format == h.write_eol_dos {
                            state.len += 1;
                            if state.len == size {
                                if buf_write_bytes(h, ptr::addr_of_mut!(state).cast()) == 0 {
                                    end = 0;
                                    break;
                                }
                                characters = characters.wrapping_add(size - state.len);
                                output = bytes.add(state.len as usize);
                            }
                            *output = b'\n';
                            output = output.add(1);
                        }
                    }
                    state.len += 1;
                    if state.len == size {
                        if buf_write_bytes(h, ptr::addr_of_mut!(state).cast()) == 0 {
                            end = 0;
                            break;
                        }
                        characters = characters.wrapping_add(size - state.len);
                        output = bytes.add(state.len as usize);
                        (h.buffer_poll)();
                        if *h.buffer_interrupt {
                            end = 0;
                            break;
                        }
                    }
                    line += 1;
                }
                if state.len > 0 && end > 0 {
                    let remaining = state.len;
                    if buf_write_bytes(h, ptr::addr_of_mut!(state).cast()) == 0 {
                        end = 0;
                    }
                    characters = characters.wrapping_add(remaining - state.len);
                }
                if end != 0 && state.len > 0 {
                    state.conversion_error = 1;
                    state.error_line = end;
                    end = 0;
                }
                if load::<i32>(buffer, h.buffer_fixeol) == 0
                    && load::<i32>(buffer, h.buffer_eof) != 0
                {
                    (h.write_bytes_native)(state.fd, c"\x1a".as_ptr().cast_mut().cast(), 1);
                }
                if !checking_conversion || end == 0 {
                    break;
                }
                checking_conversion = false;
            }
            if !checking_conversion {
                let fsync = load::<i32>(buffer, h.cleanup_b_p_fs);
                if (if fsync >= 0 {
                    fsync
                } else {
                    *h.write_fsync_enabled
                }) != 0
                {
                    let sync_error = (h.write_fsync)(descriptor);
                    if sync_error != 0 && sync_error != h.write_sync_unsupported && !device {
                        error = reovim_bufwrite_set_err_arg((h.write_error_text)(1), sync_error);
                        end = 0;
                    }
                }
                if !backup_copy && h.has_file_xattr {
                    (h.copy_file_xattr)(backup, destination);
                }
                #[cfg(unix)]
                if !backup.is_null() && !backup_copy {
                    let mut info_storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
                    let info = info_storage.as_mut_ptr().cast::<c_void>();
                    if !(h.file_info)(destination, info)
                        || load::<u64>(info, h.file_info_uid)
                            != load::<u64>(old_info, h.file_info_uid)
                        || load::<u64>(info, h.file_info_gid)
                            != load::<u64>(old_info, h.file_info_gid)
                    {
                        (h.set_descriptor_owner)(
                            descriptor,
                            load(old_info, h.file_info_uid),
                            load(old_info, h.file_info_gid),
                        );
                        if permissions >= 0 {
                            (h.set_permissions)(destination, permissions);
                        }
                    }
                    buf_set_file_id(h, buffer);
                } else if !load::<bool>(buffer, h.buffer_file_id_valid) {
                    buf_set_file_id(h, buffer);
                }
                let close_error = (h.write_close_descriptor)(descriptor);
                if close_error != 0 {
                    write_error_argument(h, &mut error, c"E512: Close failed: %s", close_error);
                    end = 0;
                }
                #[cfg(unix)]
                if made_writable {
                    permissions &= !0o200;
                }
                if permissions >= 0 {
                    (h.set_permissions)(destination, permissions);
                }
                if !backup_copy {
                    (h.set_file_acl)(destination, acl);
                }
                if destination != filename {
                    if end != 0 && (h.write_character_convert)(encoding, destination, filename) == 0
                    {
                        state.conversion_error = 1;
                        end = 0;
                    }
                    (h.remove_file)(destination);
                    ((*h.values).free)(destination.cast());
                }
            }
            if end == 0 {
                if error.message.is_null() {
                    if state.conversion_error != 0 {
                        if state.error_line == 0 {
                            write_error(
                                h,
                                error_ptr,
                                Some(CStr::from_ptr((h.write_error_text)(2).cast())),
                            );
                        } else {
                            let message = ((*h.values).malloc)(300).cast::<u8>();
                            error = WriteError {
                                number: ptr::null(),
                                message,
                                argument: 0,
                                allocated: true,
                            };
                            (h.write_conversion_error_line)(message, state.error_line);
                        }
                    } else {
                        write_error(
                            h,
                            error_ptr,
                            Some(CStr::from_ptr(
                                (h.write_error_text)(if *h.buffer_interrupt { 0 } else { 3 })
                                    .cast(),
                            )),
                        );
                    }
                }
                if !backup.is_null() {
                    if backup_copy {
                        if *h.buffer_interrupt {
                            (h.write_interrupt_message)();
                        }
                        if (h.copy_file)(backup, filename) == 0 {
                            end = 1;
                        }
                    } else if (h.rename_file)(backup, filename) == 0 {
                        end = 1;
                    }
                }
                break 'operation false;
            }
            line -= start;
            *h.no_wait_return -= 1;
            #[cfg(not(unix))]
            {
                filename = short_name;
            }
            if !filtering {
                (h.write_quoted_name)(1025, buffer, filename);
                let mut space = false;
                if state.conversion_error != 0 {
                    write_message_append(h, c" CONVERSION ERROR");
                    space = true;
                    if state.error_line != 0 {
                        (h.write_message_conversion_line)(state.error_line);
                    }
                } else if not_converted {
                    write_message_append(h, c"[NOT converted]");
                    space = true;
                } else if converted {
                    write_message_append(h, c"[converted]");
                    space = true;
                }
                if device {
                    write_message_append(h, c"[Device]");
                    space = true;
                } else if new_file {
                    write_message_append(h, c"[New]");
                    space = true;
                }
                if no_eol {
                    write_message_append(h, c"[noeol]");
                    space = true;
                }
                if (h.write_message_file_format)(file_format) {
                    space = true;
                }
                (h.write_message_counts)(space, line, characters);
                if !(h.write_shortmessage)(h.shortmess_write_flag) {
                    let abbreviated = (h.write_shortmessage)(h.shortmess_abbreviation_flag);
                    write_message_append(
                        h,
                        if append {
                            if abbreviated { c" [a]" } else { c" appended" }
                        } else if abbreviated {
                            c" [w]"
                        } else {
                            c" written"
                        },
                    );
                }
                (h.fileinfo_keep_message)((h.write_message_success)());
            }
            if reset_changed
                && whole
                && !append
                && state.conversion_error == 0
                && (overwriting
                    || CStr::from_ptr((*h.buffer_cpoptions).cast())
                        .to_bytes()
                        .contains(&b'+'))
            {
                (h.unchanged_buffer_full)(buffer, true, false);
                let tick = (*field::<Value>(buffer, h.buffer_tick_value)).data.number;
                if load::<i64>(buffer, h.buffer_last_tick).wrapping_add(1) == tick {
                    *field::<i64>(buffer, h.buffer_last_tick) = tick;
                }
                (h.write_undo_unchanged)(buffer);
                (h.write_undo_save_number)(buffer);
            }
            if overwriting {
                (h.memline_timestamp)(buffer);
                *field::<i32>(buffer, h.buffer_flags) &= if append {
                    !h.buffer_new_flag
                } else {
                    !h.buffer_write_mask
                };
            }
            if **h.write_patch_mode != 0 && do_backup {
                let original = (h.modify_filename)(filename, *h.write_patch_mode, false);
                if !backup.is_null() {
                    if original.is_null() {
                        (h.write_patch_error)(0);
                    } else if !(h.file_exists)(original) {
                        (h.rename_file)(backup, original);
                        ((*h.values).free)(backup.cast());
                        backup = ptr::null_mut();
                        #[cfg(unix)]
                        {
                            (h.set_file_times)(
                                original,
                                load::<i64>(old_info, h.file_info_access_seconds) as f64,
                                load::<i64>(old_info, h.file_info_modified_seconds) as f64,
                            );
                        }
                    }
                } else {
                    let empty_fd = if original.is_null() {
                        -1
                    } else {
                        (h.open_file)(
                            original,
                            h.write_patch_open_flags,
                            if permissions < 0 {
                                0o666
                            } else {
                                permissions & 0o777
                            },
                        )
                    };
                    if empty_fd < 0 {
                        (h.write_patch_error)(1);
                    } else {
                        (h.close_file)(empty_fd);
                    }
                }
                if !original.is_null() {
                    (h.set_permissions)(original, (h.get_permissions)(filename) & 0o777);
                    ((*h.values).free)(original.cast());
                }
            }
            if *h.keep_backup == 0
                && !backup.is_null()
                && state.conversion_error == 0
                && (h.remove_file)(backup) != 0
            {
                (h.write_patch_error)(2);
            }
            true
        };
        if !success {
            *h.no_wait_return -= 1;
        }
        *field::<bool>(buffer, h.buffer_saving) = false;
        ((*h.values).free)(backup.cast());
        if bytes != small {
            ((*h.values).free)(bytes.cast());
        }
        ((*h.values).free)(free_encoding.cast());
        ((*h.values).free)(state.converted.cast());
        if state.iconv as usize != usize::MAX {
            (h.write_iconv_close)(state.iconv);
        }
        (h.write_free_acl)(acl);
        if !error.message.is_null() {
            (h.write_quoted_name)(925, buffer, if cfg!(unix) { filename } else { short_name });
            emit_err(h, error_ptr);
            status = 0;
            if end == 0 {
                (h.write_damage_warning)();
                if (h.file_info)(filename, old_info) {
                    (h.write_store_file_info)(buffer, old_info);
                    *field::<i64>(buffer, h.read_mtime) = load(buffer, h.buffer_modified_seconds);
                    *field::<i64>(buffer, h.read_mtime_ns) =
                        load(buffer, h.buffer_modified_nanoseconds);
                }
            }
        }
        *h.message_scroll = saved_scroll;
        if status == 1 && undo_file {
            let mut hash = core::mem::MaybeUninit::<[u8; 32]>::uninit();
            (h.write_hash_finish)(hash_state, hash.as_mut_ptr().cast());
            (h.write_undo)(buffer, hash.as_mut_ptr().cast());
        }
        if !(h.write_should_abort)(status) {
            buf_write_do_post_autocmds(
                h,
                buffer,
                filename,
                args,
                append,
                filtering,
                reset_changed,
                whole,
            );
            if (h.script_aborting)() {
                status = 0;
            }
        }
        *h.buffer_interrupt.cast_mut() |= previous_interrupt;
        status
    }
}
export!(reovim_buf_write,buf_write,(buffer:*mut c_void,filename:*mut u8,short_name:*mut u8,start:i32,end:i32,args:*mut c_void,append:bool,force:bool,reset_changed:bool,filtering:bool)->i32);
