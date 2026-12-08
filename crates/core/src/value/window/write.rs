// File conversion owns no editor storage; native write buffers stay borrowed.
static WRITE_COPY_OPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump the `:w` line-copy operation count if `RVI_WRITE_STATS_PATH` is set.
pub fn dump_write_copy_stats() {
    if let Ok(path) = std::env::var("RVI_WRITE_STATS_PATH")
        && !path.is_empty()
    {
        let count = WRITE_COPY_OPS.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"copy_ops\":{count}}}\n"));
    }
}

#[cfg(unix)]
struct CowTempFile {
    path: std::ffi::CString,
    armed: bool,
}

#[cfg(unix)]
impl CowTempFile {
    fn new(path: std::ffi::CString) -> Self {
        Self { path, armed: true }
    }

    fn as_ptr(&self) -> *mut u8 {
        self.path.as_ptr().cast_mut().cast()
    }

    fn as_path(&self) -> &std::path::Path {
        use std::os::unix::ffi::OsStrExt;
        std::path::Path::new(std::ffi::OsStr::from_bytes(self.path.as_bytes()))
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

#[cfg(unix)]
impl Drop for CowTempFile {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(self.as_path());
        }
    }
}

/// Opens a private CoW temporary file in `dir` with `O_CREAT | O_EXCL | O_NOFOLLOW` (`0600`)
/// and a unique random suffix, returning `(CowTempFile, raw_fd)`.
#[cfg(unix)]
fn open_cow_temp_exclusive(dir: &std::path::Path) -> Option<(CowTempFile, i32)> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::IntoRawFd;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    #[cfg(target_os = "macos")]
    const O_NOFOLLOW_FLAG: i32 = 0x0100;
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
    const O_NOFOLLOW_FLAG: i32 = 0x20000;
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
    const O_NOFOLLOW_FLAG: i32 = 0x10000;
    #[cfg(not(any(
        target_os = "macos",
        all(
            target_os = "linux",
            any(
                target_arch = "x86_64",
                target_arch = "x86",
                target_arch = "aarch64",
                target_arch = "arm"
            )
        )
    )))]
    const O_NOFOLLOW_FLAG: i32 = 0;

    static COW_TEMP_SEQ: AtomicU64 = AtomicU64::new(1);
    let pid = std::process::id();
    for _ in 0..32 {
        let seq = COW_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let name = format!(".rvim_cow.{pid}.{seq}.{nanos:x}.tmp");
        let candidate = if dir.as_os_str().is_empty() {
            std::path::PathBuf::from(&name)
        } else {
            dir.join(&name)
        };
        let Ok(cs) = std::ffi::CString::new(candidate.as_os_str().as_bytes()) else {
            return None;
        };
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true).mode(0o600);
        if O_NOFOLLOW_FLAG != 0 {
            opts.custom_flags(O_NOFOLLOW_FLAG);
        }
        match opts.open(&candidate) {
            Ok(file) => return Some((CowTempFile::new(cs), file.into_raw_fd())),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return None,
        }
    }
    None
}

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
fn ucs2bytes(mut code: u32, flags: i32) -> ([u8; 4], usize, bool) {
    let mut buf = [0u8; 4];
    let mut len = 0;
    let little = flags & FIO_ENDIAN_L != 0;
    let mut error = false;
    if flags & FIO_UCS4 != 0 {
        let bytes = if little {
            code.to_le_bytes()
        } else {
            code.to_be_bytes()
        };
        buf[..4].copy_from_slice(&bytes);
        len = 4;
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
                buf[..2].copy_from_slice(&bytes);
                len = 2;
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
        buf[len..len + 2].copy_from_slice(&bytes);
        len += 2;
    } else {
        error = code >= 0x100;
        buf[0] = if error { 0xbf } else { code as u8 };
        len = 1;
    }
    (buf, len, error)
}
/// Pure Safe Rust BOM byte encoder for `flags` (`FIO_UTF8`, UTF-16/32).
fn make_bom_bytes(dst: &mut [u8], flags: i32) -> usize {
    if flags == FIO_LATIN1 || flags == 0 {
        return 0;
    }
    if flags == FIO_UTF8 {
        dst[..3].copy_from_slice(&[0xef, 0xbb, 0xbf]);
        return 3;
    }
    let (bytes, len, _) = ucs2bytes(0xfeff, flags);
    dst[..len].copy_from_slice(&bytes[..len]);
    len
}
/// Pure Safe Rust in-place UTF-8 -> Latin-1 converter for `buf_write_convert`.
/// Returns `(consumed_bytes, written_bytes)`.
fn convert_utf8_to_latin1_in_place(
    buf: &mut [u8],
    flags: i32,
    start_line: &mut i32,
    conversion_error: &mut i32,
    error_line: &mut i32,
) -> (usize, usize) {
    let mut consumed = 0usize;
    let mut written = 0usize;
    while consumed < buf.len() {
        let Some((size, code_i32)) = crate::utf8::decode_bounded_slice(&buf[consumed..]) else {
            break;
        };
        let code = code_i32 as u32;
        let (bytes, len, conv_err) = ucs2bytes(code, flags);
        buf[written..written + len].copy_from_slice(&bytes[..len]);
        written += len;
        if conv_err && *conversion_error == 0 {
            *conversion_error = 1;
            *error_line = *start_line;
        }
        if code == u32::from(b'\n') {
            *start_line = start_line.wrapping_add(1);
        }
        consumed += size;
    }
    (consumed, written)
}

/// Pure Safe Rust UTF-8 -> UCS-4 / UTF-16 / UCS-2 converter for `buf_write_convert`.
/// Returns `None` if `dst` has insufficient capacity, otherwise `Some((consumed_bytes, written_bytes))`.
fn convert_utf8_to_wide(
    src: &[u8],
    dst: &mut [u8],
    flags: i32,
    start_line: &mut i32,
    conversion_error: &mut i32,
    error_line: &mut i32,
) -> Option<(usize, usize)> {
    let mut consumed = 0usize;
    let mut written = 0usize;
    while consumed < src.len() {
        let Some((size, code_i32)) = crate::utf8::decode_bounded_slice(&src[consumed..]) else {
            break;
        };
        let code = code_i32 as u32;
        let need = if flags & FIO_UCS4 != 0 || (flags & FIO_UTF16 != 0 && code >= 0x10000) {
            4
        } else {
            2
        };
        if written + need > dst.len() {
            return None;
        }
        let (bytes, len, conv_err) = ucs2bytes(code, flags);
        dst[written..written + len].copy_from_slice(&bytes[..len]);
        written += len;
        if conv_err && *conversion_error == 0 {
            *conversion_error = 1;
            *error_line = *start_line;
        }
        if code == u32::from(b'\n') {
            *start_line = start_line.wrapping_add(1);
        }
        consumed += size;
    }
    Some((consumed, written))
}

/// Pure Safe Rust error format selector for `WriteError` emission.
const fn classify_write_error_kind(has_number: bool, argument: i32) -> i32 {
    if has_number {
        if argument == 0 { 1 } else { 0 }
    } else if argument != 0 {
        2
    } else {
        3
    }
}

/// Pure Safe Rust backup-copy override for `breaksymlink` / `breakhardlink` options.
#[cfg(any(unix, test))]
const fn apply_backupcopy_break_flags(
    backup_options: u32,
    valid_link: bool,
    same_as_old: bool,
    hardlinks: u64,
    mut copy: bool,
) -> bool {
    if backup_options & super::BACKUPCOPY_BREAK_SYMLINK != 0 && valid_link && !same_as_old {
        copy = false;
    }
    if backup_options & super::BACKUPCOPY_BREAK_HARDLINK != 0
        && hardlinks > 1
        && (!valid_link || same_as_old)
    {
        copy = false;
    }
    copy
}

unsafe fn buf_write_convert_with_iconv(
    state: &mut WriteBuffer,
    buffer: *mut *mut u8,
    len: *mut i32,
) -> i32 {
    // SAFETY: Caller provides valid `WriteBuffer` iconv descriptor and readable `*buffer[..*len]`.
    unsafe {
        let original = *len;
        let mut from = (*buffer).cast_const();
        let mut from_len = original as usize;
        let mut to_len = state.capacity;
        let mut to = state.converted;
        let mut incomplete = false;
        if state.first != 0 {
            eval_retired::reovim_buffer_iconv_native(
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
        if eval_retired::reovim_buffer_iconv_native(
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
unsafe fn buf_write_convert(
    state: &mut WriteBuffer,
    buffer: *mut *mut u8,
    len: *mut i32,
) -> i32 {
    // SAFETY: Caller provides valid `WriteBuffer` buffers (`*buffer[..*len]` and `state.converted[..state.capacity]`).
    unsafe {
        let flags = state.flags;
        let mut consumed = *len;
        if flags & (FIO_UCS4 | FIO_UTF16 | FIO_UCS2 | FIO_LATIN1) != 0 {
            let total = (*len).max(0) as usize;
            if flags & FIO_LATIN1 != 0 {
                let slice = core::slice::from_raw_parts_mut(*buffer, total);
                let (c, w) = convert_utf8_to_latin1_in_place(
                    slice,
                    flags,
                    &mut state.start_line,
                    &mut state.conversion_error,
                    &mut state.error_line,
                );
                consumed = c as i32;
                *len = w as i32;
            } else {
                let src = core::slice::from_raw_parts(*buffer, total);
                let dst = core::slice::from_raw_parts_mut(state.converted, state.capacity);
                let Some((c, w)) = convert_utf8_to_wide(
                    src,
                    dst,
                    flags,
                    &mut state.start_line,
                    &mut state.conversion_error,
                    &mut state.error_line,
                ) else {
                    return 0;
                };
                consumed = c as i32;
                *buffer = state.converted;
                *len = w as i32;
            }
        }
        if state.iconv as usize != usize::MAX {
            return buf_write_convert_with_iconv(state, buffer, len);
        }
        consumed
    }
}
unsafe fn buf_write_bytes(state: &mut WriteBuffer) -> i32 {
    // SAFETY: Caller provides a valid `WriteBuffer` with initialized `buffer[..len]` and `fd`.
    unsafe {
        let mut buffer = state.buffer;
        let mut len = state.len;
        let mut consumed = len;
        let mut remaining = 0;
        if state.flags & FIO_NOCONVERT == 0 {
            consumed = buf_write_convert(state, &mut buffer, &mut len);
            if consumed < 0 {
                return 0;
            }
            remaining = state.len - consumed;
        }
        state.len = remaining;
        if state.fd >= 0 && super::host::write_bytes_native(state.fd, buffer, len as usize) < len {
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

#[repr(C)]
struct WriteError {
    number: *const u8,
    message: *mut u8,
    argument: i32,
    allocated: bool,
}
extern "C" fn reovim_bufwrite_set_err_num(number: *const u8, message: *const u8) -> WriteError {
    WriteError {
        number,
        message: message.cast_mut(),
        argument: 0,
        allocated: false,
    }
}

extern "C" fn reovim_bufwrite_set_err(message: *const u8) -> WriteError {
    reovim_bufwrite_set_err_num(ptr::null(), message)
}

extern "C" fn reovim_bufwrite_set_err_arg(message: *const u8, argument: i32) -> WriteError {
    WriteError {
        argument,
        ..reovim_bufwrite_set_err(message)
    }
}

unsafe fn emit_err(error: &WriteError) {
    // SAFETY: Non-null pointers inside `error` and `IO_BUFFER` are valid NUL-terminated C strings.
    unsafe {
        let kind = classify_write_error_kind(!error.number.is_null(), error.argument);
        let num_str = if error.number.is_null() {
            ""
        } else {
            CStr::from_ptr(error.number.cast()).to_str().unwrap_or("")
        };
        let msg_str = if error.message.is_null() {
            ""
        } else {
            CStr::from_ptr(error.message.cast()).to_str().unwrap_or("")
        };
        let io_str = if super::IO_BUFFER.is_null() {
            ""
        } else {
            CStr::from_ptr(super::IO_BUFFER.cast())
                .to_str()
                .unwrap_or("")
        };
        let err_ptr = crate::runtime_rs::uv::error::UvError(error.argument).message_ptr();
        let err_str = if err_ptr.is_null() {
            ""
        } else {
            CStr::from_ptr(err_ptr.cast()).to_str().unwrap_or("")
        };
        super::host::emit_write_error(kind, num_str, msg_str, io_str, err_str);
        if error.allocated {
            crate::allocation::xfree(error.message.cast());
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn get_fileinfo_os(filename: *mut u8,
    previous_info: *mut c_void,
    overwriting: bool,
    permissions: *mut i32,
    device: *mut bool,
    new_file: *mut bool,
    error: *mut c_void,
) -> i32 {
    unsafe {
        let kind = if filename.is_null() {
            super::NODE_OTHER
        } else {
            super::host::node_type(filename) as u8 as i8 as i32
        };
        let mut error_kind = None;
        if kind == super::NODE_OTHER {
            error_kind = Some(0);
        } else if kind == super::NODE_WRITABLE {
            *device = true;
            *new_file = true;
            *permissions = -1;
        } else {
            *permissions = super::host::get_permissions(filename);
            if *permissions < 0 {
                *new_file = true;
            } else if super::host::is_directory(filename) {
                error_kind = Some(1);
            }
            if error_kind.is_none() && overwriting {
                super::host::file_info(filename, previous_info.cast());
            }
        }
        if let Some(kind) = error_kind {
            error
                .cast::<WriteError>()
                .write(reovim_bufwrite_set_err_num(
                    if kind == 0 { c"E503" } else { c"E502" }.as_ptr().cast(),
                    super::host::write_error_message(kind),
                ));
            return 0;
        }
        1
    }
}
unsafe fn check_mtime(buffer: *mut c_void, info: *mut c_void) -> i32 {
    unsafe {
        let seconds = load::<i64>(buffer, crate::value::window::READ_MTIME);
        if seconds != 0
            && eval_retired::reovim_buffer_time_differs(
                info,
                seconds,
                load(buffer, crate::value::window::READ_MTIME_NS),
            )
        {
            reovim_base::editor_globals::set_msg_scroll(1);
            reovim_base::editor_globals::set_msg_silent(0);
            super::host::write_changed_warning();
            if super::host::confirm_changed_write() == i32::from(b'n') {
                return 0;
            }
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        1
    }
}
unsafe fn buf_get_backup_name(filename: *mut u8,
    directories: *mut *mut u8,
    no_dot: bool,
    extension: *mut u8,
) -> *mut u8 {
    unsafe {
        let length = super::host::backup_option_part(directories, super::IO_BUFFER);
        let end = super::IO_BUFFER.add(length);
        if **directories == 0 && !super::host::is_directory(super::IO_BUFFER) {
            let mut failed = ptr::null_mut();
            let result = super::host::mkdir_backup(super::IO_BUFFER, &mut failed);
            if result != 0 {
                let failed_str = if failed.is_null() {
                    ""
                } else {
                    CStr::from_ptr(failed.cast()).to_str().unwrap_or("")
                };
                let err_ptr = crate::runtime_rs::uv::error::UvError(result).message_ptr();
                let err_str = if err_ptr.is_null() {
                    ""
                } else {
                    CStr::from_ptr(err_ptr.cast()).to_str().unwrap_or("")
                };
                super::host::mkdir_backup_error(failed_str, err_str);
                crate::allocation::xfree(failed.cast());
            }
        }
        let mut backup = ptr::null_mut();
        if length > 1 && super::host::after_path_separator(super::IO_BUFFER, end) && *end.sub(1) == *end.sub(2)
        {
            let name = super::host::percent_swap_name(super::IO_BUFFER, end, filename);
            if !name.is_null() {
                backup = eval_retired::modname(name, extension, no_dot);
                crate::allocation::xfree(name.cast());
            }
        }
        if backup.is_null() {
            let root = super::host::file_in_directory(filename, super::IO_BUFFER);
            if !root.is_null() {
                backup = eval_retired::modname(root, extension, no_dot);
                crate::allocation::xfree(root.cast());
            }
        }
        backup
    }
}
export!(entry "buf_get_backup_name", buf_get_backup_name_entry, buf_get_backup_name, (filename:*mut u8,directories:*mut *mut u8,no_dot:bool,extension:*mut u8)->*mut u8);

#[allow(clippy::too_many_arguments)]
unsafe fn get_fileinfo(buffer: *mut c_void,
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
        if get_fileinfo_os(filename,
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
            *readonly = !super::host::file_is_writable(filename);
            if !force && *readonly {
                let cpoption = CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'W');
                error
                    .cast::<WriteError>()
                    .write(reovim_bufwrite_set_err_num(
                        if cpoption { c"E504" } else { c"E505" }.as_ptr().cast(),
                        super::host::write_readonly_message(cpoption),
                    ));
                return 0;
            }
            if overwriting && !force && check_mtime(buffer, previous_info) == 0 {
                return 0;
            }
        }
        1
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn buf_write_do_post_autocmds(buffer: *mut c_void,
    filename: *mut u8,
    args: *mut c_void,
    append: bool,
    filtering: bool,
    reset_changed: bool,
    whole: bool,
) {
    unsafe {
        *field::<i32>(*super::host::current_buf(), crate::value::window::BUFFER_NOEOL_LINE) = 0;
        let mut context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(
            context.as_mut_ptr().cast(),
            buffer,
        );
        let event = if append {
            super::EVENT_FILEAPPENDPOST
        } else if filtering {
            super::EVENT_FILTERWRITEPOST
        } else if reset_changed && whole {
            super::EVENT_BUFWRITEPOST
        } else {
            super::EVENT_FILEWRITEPOST
        };
        super::host::write_event(
            event,
            if filtering && !append {
                ptr::null_mut()
            } else {
                filename
            },
            filename,
            *super::host::current_buf(),
            args,
        );
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(
            context.as_mut_ptr().cast(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn buf_write_do_autocmds(mut buffer: *mut c_void,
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
        let old_count = load::<i32>(buffer, crate::value::window::BUF_LINES);
        let saved_scroll = reovim_base::editor_globals::msg_scroll();
        let empty_memline =
            load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null();
        let name = *short_name;
        let full_alias =
            *full_name == load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME);
        let short_alias = name == load::<*mut u8>(buffer, crate::value::window::BUF_SFNAME);
        let filename_full_alias =
            *filename == load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME);
        let filename_short_alias =
            *filename == load::<*mut u8>(buffer, crate::value::window::BUF_SFNAME);
        let mut context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(
            context.as_mut_ptr().cast(),
            buffer,
        );
        let mut reference = BufferRef {
            buffer,
            number: load(buffer, crate::value::window::BUF_NUMBER),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        let mut did_command = false;
        let mut nofile_error = false;
        if append {
            did_command = super::host::write_event(
                super::EVENT_FILEAPPENDCMD,
                name,
                name,
                *super::host::current_buf(),
                args,
            );
            if !did_command {
                if overwriting && bt_nofilename(*super::host::current_buf()) {
                    nofile_error = true;
                } else {
                    super::host::write_event(
                        super::EVENT_FILEAPPENDPRE,
                        name,
                        name,
                        *super::host::current_buf(),
                        args,
                    );
                }
            }
        } else if filtering {
            super::host::write_event(
                super::EVENT_FILTERWRITEPRE,
                ptr::null_mut(),
                name,
                *super::host::current_buf(),
                args,
            );
        } else if reset_changed && whole {
            let was_changed =
                crate::value::window::eval_retired::reovim_window_buffer_changed(*super::host::current_buf());
            did_command =
                super::host::write_event(super::EVENT_BUFWRITECMD, name, name, *super::host::current_buf(), args);
            if did_command {
                if was_changed
                    && !crate::value::window::eval_retired::reovim_window_buffer_changed(
                        *super::host::current_buf(),
                    )
                {
                    super::host::write_undo_unchanged(*super::host::current_buf());
                    super::host::write_undo_save_number(*super::host::current_buf());
                }
            } else if overwriting && bt_nofilename(*super::host::current_buf()) {
                nofile_error = true;
            } else {
                super::host::write_event(super::EVENT_BUFWRITEPRE, name, name, *super::host::current_buf(), args);
            }
        } else {
            did_command = super::host::write_event(
                super::EVENT_FILEWRITECMD,
                name,
                name,
                *super::host::current_buf(),
                args,
            );
            if !did_command {
                if overwriting && bt_nofilename(*super::host::current_buf()) {
                    nofile_error = true;
                } else {
                    super::host::write_event(
                        super::EVENT_FILEWRITEPRE,
                        name,
                        name,
                        *super::host::current_buf(),
                        args,
                    );
                }
            }
        }
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(
            context.as_mut_ptr().cast(),
        );
        if !bufref_valid(&mut reference) {
            buffer = ptr::null_mut();
        }
        if buffer.is_null()
            || (load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null()
                && !empty_memline)
            || did_command
            || nofile_error
            || super::host::script_aborting()
        {
            if !buffer.is_null()
                && *super::COMMAND_FLAGS & crate::value::window::LOCK_MARKS_FLAG != 0
            {
                *field::<crate::value::mbyte::Position>(
                    buffer,
                    crate::value::window::BUFFER_OPERATION_START,
                ) = original_start;
                *field::<crate::value::mbyte::Position>(
                    buffer,
                    crate::value::window::BUFFER_OPERATION_END,
                ) = original_end;
            }
            *super::host::no_wait_return() -= 1;
            reovim_base::editor_globals::set_msg_scroll(saved_scroll);
            if nofile_error {
                let bt = load::<*const u8>(
                    *super::host::current_buf(),
                    crate::value::window::CLEANUP_B_P_BT,
                );
                let bt_str = if bt.is_null() {
                    ""
                } else {
                    CStr::from_ptr(bt.cast()).to_str().unwrap_or("")
                };
                super::host::write_event_error(0, bt_str);
            }
            if nofile_error || super::host::script_aborting() {
                return 0;
            }
            if did_command {
                if buffer.is_null() {
                    return 1;
                }
                if overwriting {
                    super::host::memline_timestamp(buffer);
                    *field::<i32>(buffer, crate::value::window::BUFFER_FLAGS) &= if append {
                        !crate::value::window::BUFFER_NEW_FLAG
                    } else {
                        !super::BUFFER_WRITE_MASK
                    };
                }
                if reset_changed
                    && load::<i32>(buffer, crate::value::window::BUFFER_CHANGED_FLAG) != 0
                    && !append
                    && (overwriting
                        || CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                            .to_bytes()
                            .contains(&b'+'))
                {
                    return 0;
                }
                return 1;
            }
            if !super::host::script_aborting() {
                super::host::write_event_error(1, "");
            }
            return 0;
        }
        let count = load::<i32>(buffer, crate::value::window::BUF_LINES);
        if count != old_count {
            if whole {
                *end = count;
            } else if count > old_count {
                *end += count - old_count;
            } else {
                *end -= old_count - count;
                if *end < start {
                    *super::host::no_wait_return() -= 1;
                    reovim_base::editor_globals::set_msg_scroll(saved_scroll);
                    super::host::write_event_error(2, "");
                    return 0;
                }
            }
        }
        if full_alias {
            *full_name = load(buffer, crate::value::window::BUFFER_FULL_NAME);
        }
        if short_alias {
            *short_name = load(buffer, crate::value::window::BUF_SFNAME);
        }
        if filename_full_alias {
            *filename = load(buffer, crate::value::window::BUFFER_FULL_NAME);
        }
        if filename_short_alias {
            *filename = load(buffer, crate::value::window::BUF_SFNAME);
        }
        2
    }
}

impl WriteError {
    fn set_translated(&mut self, text: Option<&CStr>, argument: Option<i32>) {
        // SAFETY: `text` (when `Some`) is a NUL-terminated `CStr`; `reovim_value_translate` runs on the main thread.
        let message = unsafe {
            text.map_or(ptr::null(), |text| {
                crate::value::typval_retired::reovim_value_translate(text.as_ptr().cast())
            })
        };
        *self = match argument {
            Some(arg) => reovim_bufwrite_set_err_arg(message, arg),
            None => reovim_bufwrite_set_err(message),
        };
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn buf_write_make_backup(filename: *mut u8,
    append: bool,
    old_info: *mut c_void,
    acl: *mut c_void,
    permissions: i32,
    backup_options: u32,
    readonly: bool,
    force: bool,
    copy: *mut bool,
    backup: *mut *mut u8,
    error: &mut WriteError,
) -> i32 {
    unsafe {
        let mut storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
        let info = storage.as_mut_ptr().cast::<c_void>();
        if backup_options & super::BACKUPCOPY_YES != 0 || append {
            *copy = true;
        } else if backup_options & super::BACKUPCOPY_AUTO != 0 {
            if super::host::file_hardlinks(old_info.cast()) > 1
                || !super::host::file_info_link(filename, info.cast())
                || !super::host::file_info_same(info.cast(), old_info.cast())
            {
                *copy = true;
            } else {
                let directory_length = super::host::title_path_tail(filename).offset_from(filename) as usize;
                debug_assert!(directory_length < crate::value::window::PATH_SIZE);
                let mut temporary = vec![0u8; crate::value::window::PATH_SIZE];
                let temporary_name = temporary.as_mut_ptr();
                ptr::copy_nonoverlapping(filename, temporary_name, directory_length);
                *temporary_name.add(directory_length) = 0;
                let mut number = 4913;
                loop {
                    let digits = WindowDecimal::new(number);
                    fileinfo_append(
                        &mut temporary[directory_length..crate::value::window::PATH_SIZE],
                        digits.digits(),
                    );
                    if !super::host::file_info_link(temporary_name, info.cast()) {
                        break;
                    }
                    number = number.wrapping_add(123);
                }
                let descriptor =
                    super::host::open_file(temporary_name, super::BACKUP_PROBE_OPEN_FLAGS, permissions);
                if descriptor < 0 {
                    *copy = true;
                } else {
                    #[cfg(unix)]
                    {
                        super::host::set_descriptor_owner(
                            descriptor,
                            load(old_info, super::FILE_INFO_UID),
                            load(old_info, super::FILE_INFO_GID),
                        );
                        if !super::host::file_info(temporary_name, info.cast())
                            || load::<u64>(info, super::FILE_INFO_UID)
                                != load::<u64>(old_info, super::FILE_INFO_UID)
                            || load::<u64>(info, super::FILE_INFO_GID)
                                != load::<u64>(old_info, super::FILE_INFO_GID)
                            || load::<u64>(info, super::FILE_INFO_MODE) as i32 != permissions
                        {
                            *copy = true;
                        }
                    }
                    super::host::close_file(descriptor);
                    super::host::remove_file(temporary_name);
                }
            }
        }
        #[cfg(unix)]
        if backup_options & (super::BACKUPCOPY_BREAK_SYMLINK | super::BACKUPCOPY_BREAK_HARDLINK)
            != 0
        {
            let valid_link = super::host::file_info_link(filename, info.cast());
            let same_as_old =
                valid_link && super::host::file_info_same(info.cast(), old_info.cast());
            *copy = apply_backupcopy_break_flags(
                backup_options,
                valid_link,
                same_as_old,
                super::host::file_hardlinks(old_info.cast()),
                *copy,
            );
        }
        let extension = if **super::BACKUP_EXTENSION == 0 {
            c".bak".as_ptr().cast_mut().cast()
        } else {
            *super::BACKUP_EXTENSION
        };
        let mut directories = *super::BACKUP_DIRECTORIES;
        if *copy {
            let mut allocation_error = false;
            while *directories != 0 {
                *backup = buf_get_backup_name(filename, &mut directories, false, extension);
                if (*backup).is_null() {
                    allocation_error = true;
                    break;
                }
                let mut new_storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
                let new_info = new_storage.as_mut_ptr().cast::<c_void>();
                let mut valid_new_info = super::host::file_info(*backup, new_info.cast());
                if valid_new_info {
                    if super::host::file_info_same(new_info.cast(), old_info.cast()) {
                        crate::allocation::xfree((*backup).cast());
                        *backup = ptr::null_mut();
                    } else if *super::KEEP_BACKUP == 0 {
                        let name_length = CStr::from_ptr((*backup).cast()).to_bytes().len();
                        let extension_length = CStr::from_ptr(extension.cast()).to_bytes().len();
                        let replace =
                            (*backup).add(name_length.saturating_sub(1 + extension_length));
                        *replace = b'z';
                        while *replace > b'a' && super::host::file_info(*backup, new_info.cast()) {
                            *replace -= 1;
                        }
                        if *replace == b'a' {
                            crate::allocation::xfree((*backup).cast());
                            *backup = ptr::null_mut();
                        }
                    }
                }
                if !(*backup).is_null() {
                    super::host::remove_file(*backup);
                    if super::host::copy_file(filename, *backup) != 0 {
                        error.set_translated(
                            Some(c"E509: Cannot create backup file (add ! to override)"),
                            None,
                        );
                        crate::allocation::xfree((*backup).cast());
                        *backup = ptr::null_mut();
                        continue;
                    }
                    super::host::set_permissions(*backup, permissions & 0o777);
                    #[cfg(unix)]
                    {
                        // A nonexistent backup has no initialized pre-copy stat. Query the created
                        // file before reading its group, rather than reading native uninitialized data.
                        if !valid_new_info {
                            valid_new_info = super::host::file_info(*backup, new_info.cast());
                        }
                        if (!valid_new_info
                            || load::<u64>(new_info, super::FILE_INFO_GID)
                                != load::<u64>(old_info, super::FILE_INFO_GID))
                            && super::host::set_file_owner(
                                *backup,
                                u64::MAX,
                                load(old_info, super::FILE_INFO_GID),
                            ) != 0
                        {
                            super::host::set_permissions(
                                *backup,
                                (permissions & 0o707) | ((permissions & 0o7) << 3),
                            );
                        }
                        super::host::set_file_times(
                            *backup,
                            load::<i64>(old_info, super::FILE_INFO_ACCESS_SECONDS) as f64,
                            load::<i64>(old_info, crate::value::window::FILE_INFO_MODIFIED_SECONDS)
                                as f64,
                        );
                    }
                    super::host::set_file_acl(*backup, acl);
                    if super::HAS_FILE_XATTR {
                        super::host::copy_file_xattr(filename, *backup);
                    }
                    error.set_translated(None, None);
                    break;
                }
            }
            if (*backup).is_null() && error.message.is_null() {
                error.set_translated(
                    Some(c"E509: Cannot create backup file (add ! to override)"),
                    None,
                );
            }
            if (allocation_error || !error.message.is_null()) && !force {
                return 0;
            }
            error.set_translated(None, None);
        } else {
            if readonly
                && CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'W')
            {
                *error = reovim_bufwrite_set_err_num(
                    c"E504".as_ptr().cast(),
                    super::host::write_readonly_message(true),
                );
                return 0;
            }
            while *directories != 0 {
                *backup = buf_get_backup_name(filename, &mut directories, false, extension);
                if !(*backup).is_null() && *super::KEEP_BACKUP == 0 && super::host::file_exists(*backup) {
                    let name_length = CStr::from_ptr((*backup).cast()).to_bytes().len();
                    let extension_length = CStr::from_ptr(extension.cast()).to_bytes().len();
                    let replace = (*backup).add(name_length.saturating_sub(1 + extension_length));
                    *replace = b'z';
                    while *replace > b'a' && super::host::file_exists(*backup) {
                        *replace -= 1;
                    }
                    if *replace == b'a' {
                        crate::allocation::xfree((*backup).cast());
                        *backup = ptr::null_mut();
                    }
                }
                if !(*backup).is_null() {
                    if eval_retired::vim_rename(filename, *backup) == 0 {
                        break;
                    }
                    crate::allocation::xfree((*backup).cast());
                    *backup = ptr::null_mut();
                }
            }
            if (*backup).is_null() && !force {
                error.set_translated(
                    Some(c"E510: Can't make backup file (add ! to override)"),
                    None,
                );
                return 0;
            }
        }
        1
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn restore_write_backup(backup: *mut u8,
    copy: bool,
    destination: *mut u8,
    filename: *mut u8,
    is_cow_temp: bool,
    new_file: bool,
    end: &mut i32,
) {
    unsafe {
        if !backup.is_null() && (destination == filename || is_cow_temp) {
            if copy {
                if !super::host::file_exists(filename) {
                    eval_retired::vim_rename(backup, filename);
                }
                if super::host::file_exists(filename) {
                    super::host::remove_file(backup);
                }
            } else {
                eval_retired::vim_rename(backup, filename);
            }
        }
        if !new_file && !super::host::file_exists(filename) {
            *end = 0;
        }
        if !is_cow_temp && destination != filename {
            crate::allocation::xfree(destination.cast());
        }
    }
}
unsafe fn write_message_append(text: &CStr) {
    unsafe {
        let length = CStr::from_ptr(super::IO_BUFFER.cast()).to_bytes().len();
        let translated = crate::value::typval_retired::reovim_value_translate(text.as_ptr().cast());
        fileinfo_append(
            core::slice::from_raw_parts_mut(super::IO_BUFFER.add(length), 1025 - length),
            CStr::from_ptr(translated.cast()).to_bytes(),
        );
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn buf_write(mut buffer: *mut c_void,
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
        let saved_scroll = reovim_base::editor_globals::msg_scroll();
        let mut previous_interrupt = *super::host::buffer_interrupt();
        let whole = start == 1 && end == load::<i32>(buffer, crate::value::window::BUF_LINES);
        let mut undo_file = false;
        let mut hash_context = core::mem::MaybeUninit::<[usize; 16]>::uninit();
        let hash_state = hash_context.as_mut_ptr().cast::<c_void>();
        let backup_options = super::host::write_get_backup_options(buffer);
        if filename.is_null() || *filename == 0 {
            return 0;
        }
        if load::<*mut c_void>(buffer, crate::value::window::BUFFER_MEMFILE).is_null() {
            super::host::write_initial_error(false);
            return 0;
        }
        if super::host::write_check_secure() {
            return 0;
        }
        if CStr::from_ptr(filename.cast()).to_bytes().len() >= crate::value::window::PATH_SIZE {
            super::host::write_initial_error(true);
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
        reovim_base::editor_globals::set_ex_no_reprint(true);
        if load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME).is_null()
            && reset_changed
            && whole
            && buffer == *super::host::current_buf()
            && !bt_nofilename(buffer)
            && !filtering
            && (!append
                || CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'P'))
            && CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                .to_bytes()
                .contains(&b'F')
        {
            if eval_retired::set_rw_fname(filename, short_name) == 0 {
                return 0;
            }
            buffer = *super::host::current_buf();
        }
        if short_name.is_null() {
            short_name = filename;
        }
        let mut full_name = filename;
        #[cfg(unix)]
        {
            filename = short_name;
        }
        let original_name = load::<*mut u8>(buffer, crate::value::window::BUFFER_FULL_NAME);
        let overwriting =
            !original_name.is_null() && super::host::compare_filename(full_name, original_name) == 0;
        *super::host::no_wait_return() += 1;
        let original_start = load::<crate::value::mbyte::Position>(
            buffer,
            crate::value::window::BUFFER_OPERATION_START,
        );
        let original_end = load::<crate::value::mbyte::Position>(
            buffer,
            crate::value::window::BUFFER_OPERATION_END,
        );
        let start_position = field::<crate::value::mbyte::Position>(
            buffer,
            crate::value::window::BUFFER_OPERATION_START,
        );
        (*start_position).line = start;
        (*start_position).col = 0;
        let end_position = field::<crate::value::mbyte::Position>(
            buffer,
            crate::value::window::BUFFER_OPERATION_END,
        );
        (*end_position).line = end;
        (*end_position).col = 0;
        let event_status = buf_write_do_autocmds(buffer,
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
        if *super::COMMAND_FLAGS & crate::value::window::LOCK_MARKS_FLAG != 0 {
            *field::<crate::value::mbyte::Position>(
                buffer,
                crate::value::window::BUFFER_OPERATION_START,
            ) = original_start;
            *field::<crate::value::mbyte::Position>(
                buffer,
                crate::value::window::BUFFER_OPERATION_END,
            ) = original_end;
        }
        reovim_base::editor_globals::set_msg_scroll(i32::from(!(super::host::write_shortmessage(super::SHORTMESS_OVERWRITE_FLAG) && !*super::EXITING)));
        if !filtering {
            eval_retired::reovim_write_busy_message(
                buffer,
                if cfg!(unix) { filename } else { short_name },
            );
        }
        reovim_base::editor_globals::set_msg_scroll(0);
        let mut small_storage = core::mem::MaybeUninit::<[u8; 256]>::uninit();
        let small = small_storage.as_mut_ptr().cast::<u8>();
        let mut bytes = super::host::write_try_malloc(super::WRITE_BUFFER_SIZE as usize);
        let size = if bytes.is_null() {
            bytes = small;
            256
        } else {
            super::WRITE_BUFFER_SIZE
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
            if get_fileinfo(buffer,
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
                    super::host::file_info(filename, old_info.cast());
                }
                acl = super::host::write_get_acl(filename);
            }
            let mut do_backup = *super::WRITE_BACKUP_ENABLED != 0
                || *super::KEEP_BACKUP != 0
                || **super::WRITE_PATCH_MODE != 0;
            if do_backup
                && **super::WRITE_BACKUP_SKIP != 0
                && super::host::write_skip_file(*super::WRITE_BACKUP_SKIP, short_name, full_name)
            {
                do_backup = false;
            }
            previous_interrupt = *super::host::buffer_interrupt();
            *super::host::buffer_interrupt().cast_mut() = false;
            *field::<bool>(buffer, crate::value::window::BUFFER_SAVING) = true;
            if !(append && **super::WRITE_PATCH_MODE == 0)
                && !filtering
                && permissions >= 0
                && do_backup
                && buf_write_make_backup(filename,
                    append,
                    old_info,
                    acl,
                    permissions,
                    backup_options,
                    readonly,
                    force,
                    &mut backup_copy,
                    &mut backup,
                    &mut error,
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
                && load::<u64>(old_info, super::FILE_INFO_UID) == super::host::write_user_id()
                && !CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'W')
            {
                permissions |= 0o200;
                super::host::set_permissions(filename, permissions);
                made_writable = true;
            }
            if force
                && overwriting
                && !CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'Z')
            {
                *field::<i32>(buffer, crate::value::window::BUFFER_READONLY) = 0;
                reovim_base::editor_globals::set_need_maketitle(1);
                super::host::status_redraw_all();
            }
            end = end.min(load(buffer, crate::value::window::BUF_LINES));
            if load::<i32>(buffer, crate::value::window::BUFFER_MLFLAGS)
                & crate::value::window::EMPTY_ML_FLAG
                != 0
            {
                start = end + 1;
            }
            if reset_changed && !new_file && overwriting && !(*super::EXITING && !backup.is_null())
            {
                let fsync = load::<i32>(buffer, super::CLEANUP_B_P_FS);
                super::host::write_preserve(
                    buffer,
                    if fsync >= 0 {
                        fsync
                    } else {
                        *super::WRITE_FSYNC_ENABLED
                    } != 0,
                );
                if *super::host::buffer_interrupt() {
                    error.set_translated(
                        Some(CStr::from_ptr(super::host::write_error_text(0).cast())),
                        None,
                    );
                    restore_write_backup(backup,
                        backup_copy,
                        destination,
                        filename,
                        false,
                        new_file,
                        &mut end,
                    );
                    break 'operation false;
                }
            }
            destination = filename;
            #[cfg(unix)]
            let mut cow_temp: Option<CowTempFile> = None;
            #[cfg(unix)]
            let mut cow_copy_back = false;
            #[cfg(unix)]
            let mut cow_orig_mode: Option<u32> = None;
            let encoding = if !args.is_null()
                && load::<i32>(args, super::WRITE_EX_FORCE_ENCODING) != 0
            {
                let encoding = load::<*mut u8>(args, super::EX_COMMAND_NAME).add(load::<i32>(
                    args,
                    super::WRITE_EX_FORCE_ENCODING,
                )
                    as usize);
                let canonical =
                    crate::value::mbyte::reovim_enc_canonize(encoding);
                free_encoding = canonical;
                canonical
            } else {
                load::<*mut u8>(buffer, super::CLEANUP_B_P_FENC)
            };
            let converted = eval_retired::reovim_write_need_conversion(encoding);
            let mut write_flags = 0;
            if converted {
                write_flags = eval_retired::get_fio_flags(encoding);
                if write_flags & (FIO_UCS2 | FIO_UCS4 | FIO_UTF16 | FIO_UTF8) != 0 {
                    state.capacity = size as usize
                        * if write_flags & (FIO_UCS2 | FIO_UTF16 | FIO_UTF8) != 0 {
                            2
                        } else {
                            4
                        };
                    state.converted = super::host::write_try_malloc(state.capacity);
                    if state.converted.is_null() {
                        end = 0;
                    }
                }
            }
            if converted && write_flags == 0 {
                state.iconv = crate::value::mbyte::reovim_my_iconv_open(
                    encoding,
                    c"utf-8".as_ptr().cast_mut().cast()
                );
                if state.iconv as usize != usize::MAX {
                    state.capacity = size as usize * super::WRITE_ICONV_MULTIPLIER;
                    state.converted = super::host::write_try_malloc(state.capacity);
                    if state.converted.is_null() {
                        end = 0;
                    }
                    state.first = 1;
                } else if **super::WRITE_CHARCONVERT != 0 {
                    destination = eval_retired::vim_tempname();
                    if destination.is_null() {
                        error.set_translated(
                            Some(c"E214: Can't find temp file for writing"),
                            None,
                        );
                        restore_write_backup(backup,
                            backup_copy,
                            destination,
                            filename,
                            false,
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
                    error.set_translated(
                        Some(c"E213: Cannot convert (add ! to write without conversion)"),
                        None,
                    );
                    restore_write_backup(backup,
                        backup_copy,
                        destination,
                        filename,
                        false,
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
                    #[cfg(unix)]
                    let mut cow_preopened_fd: Option<i32> = None;
                    #[cfg(unix)]
                    if !append
                        && destination == filename
                        && cow_temp.is_none()
                        && reovim_storage::large_file::is_same_backing_file(buffer, destination)
                    {
                        use std::os::unix::ffi::OsStrExt;
                        use std::os::unix::fs::MetadataExt;
                        // Verify the target path is writable via `access(W_OK)` without opening
                        // `O_WRONLY`, so read-only files (e.g. 0444 with `cpo+=W`) still fail with
                        // E212 instead of being bypassed via sibling rename.
                        if reovim_base::libc_ext::access(destination.cast(), 2) == 0 {
                            let dst_bytes = CStr::from_ptr(destination.cast()).to_bytes();
                            let dst_path =
                                std::path::Path::new(std::ffi::OsStr::from_bytes(dst_bytes));
                            if let Ok(sym_meta) = std::fs::symlink_metadata(dst_path) {
                                cow_copy_back = backup_copy
                                    || (backup_options & super::BACKUPCOPY_YES != 0)
                                    || sym_meta.file_type().is_symlink()
                                    || sym_meta.nlink() > 1;
                            }
                            if let Ok(meta) = std::fs::metadata(dst_path) {
                                let mut orig_mode = meta.mode() & 0o7777;
                                if made_writable {
                                    orig_mode &= !0o200;
                                }
                                cow_orig_mode = Some(orig_mode);
                            }
                            let sibling_dir = dst_path
                                .parent()
                                .unwrap_or_else(|| std::path::Path::new(""));
                            if let Some((tmp, fd)) = open_cow_temp_exclusive(sibling_dir) {
                                destination = tmp.as_ptr();
                                cow_temp = Some(tmp);
                                cow_preopened_fd = Some(fd);
                            } else if let Some((tmp, fd)) =
                                open_cow_temp_exclusive(&std::env::temp_dir())
                            {
                                destination = tmp.as_ptr();
                                cow_temp = Some(tmp);
                                cow_copy_back = true;
                                cow_preopened_fd = Some(fd);
                            }
                        }
                    }
                    let open_flags = super::WRITE_OPEN_BASE
                        | if append {
                            super::WRITE_OPEN_APPEND
                                | if force { super::WRITE_OPEN_CREATE } else { 0 }
                        } else {
                            super::WRITE_OPEN_CREATE | super::WRITE_OPEN_TRUNCATE
                        };
                    let mode = if permissions < 0 {
                        0o666
                    } else {
                        permissions & 0o777
                    };
                    loop {
                        #[cfg(unix)]
                        {
                            descriptor = if let Some(fd) = cow_preopened_fd.take() {
                                fd
                            } else {
                                super::host::open_file(destination, open_flags, mode)
                            };
                        }
                        #[cfg(not(unix))]
                        {
                            descriptor = super::host::open_file(destination, open_flags, mode);
                        }
                        if descriptor >= 0 {
                            break;
                        }
                        if error.message.is_null() {
                            #[cfg(unix)]
                            {
                                let mut info_storage =
                                    core::mem::MaybeUninit::<[usize; 64]>::uninit();
                                let info = info_storage.as_mut_ptr().cast::<c_void>();
                                if (!new_file && super::host::file_hardlinks(old_info.cast()) > 1)
                                    || (super::host::file_info_link(filename, info.cast())
                                        && !super::host::file_info_same(info.cast(), old_info.cast()))
                                {
                                    error.set_translated(
                                        Some(c"E166: Can't open linked file for writing"),
                                        None,
                                    );
                                } else {
                                    error.set_translated(
                                        Some(c"E212: Can't open file for writing: %s"),
                                        Some(descriptor),
                                    );
                                    if force
                                        && !CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                                            .to_bytes()
                                            .contains(&b'W')
                                        && permissions >= 0
                                    {
                                        if permissions & 0o200 == 0 {
                                            made_writable = true;
                                        }
                                        permissions |= 0o200;
                                        if load::<u64>(old_info, super::FILE_INFO_UID)
                                            != super::host::write_user_id()
                                            || load::<u64>(old_info, super::FILE_INFO_GID)
                                                != super::host::write_group_id()
                                        {
                                            permissions &= 0o777;
                                        }
                                        if !append {
                                            super::host::remove_file(destination);
                                        }
                                        continue;
                                    }
                                }
                            }
                            #[cfg(not(unix))]
                            {
                                error.set_translated(
                                    Some(c"E212: Can't open file for writing: %s"),
                                    Some(descriptor),
                                );
                                if force
                                    && !CStr::from_ptr((*h.buffer_cpoptions).cast())
                                        .to_bytes()
                                        .contains(&b'W')
                                    && permissions >= 0
                                {
                                    if !append {
                                        super::host::remove_file(destination);
                                    }
                                    continue;
                                }
                            }
                        }
                        restore_write_backup(backup,
                            backup_copy,
                            destination,
                            filename,
                            #[cfg(unix)]
                            cow_temp.is_some(),
                            #[cfg(not(unix))]
                            false,
                            new_file,
                            &mut end,
                        );
                        break 'operation false;
                    }
                    state.fd = descriptor;
                }
                error.set_translated(None, None);
                state.buffer = bytes;
                characters = 0i64;
                let forced_binary = if args.is_null() {
                    0
                } else {
                    load::<i32>(args, super::WRITE_EX_FORCE_BINARY)
                };
                let binary = if forced_binary != 0 {
                    i32::from(forced_binary == super::WRITE_FORCE_BINARY)
                } else {
                    load::<i32>(buffer, crate::value::window::BUFFER_BINARY)
                };
                if load::<i32>(buffer, crate::value::window::BUFFER_BOM) != 0
                    && binary == 0
                    && (!append || permissions < 0)
                {
                    let bom_flags = eval_retired::get_fio_flags(encoding);
                    state.len = make_bom_bytes(core::slice::from_raw_parts_mut(bytes, 4), bom_flags) as i32;
                    if state.len > 0 {
                        state.flags = FIO_NOCONVERT | write_flags;
                        if buf_write_bytes(&mut state) == 0 {
                            end = 0;
                        } else {
                            characters = characters.wrapping_add(i64::from(state.len));
                        }
                    }
                }
                state.start_line = start;
                undo_file = load::<i32>(buffer, crate::value::window::BUFFER_UNDOFILE) != 0
                    && overwriting
                    && !append
                    && !filtering
                    && reset_changed
                    && !checking_conversion;
                if undo_file {
                    super::host::write_hash_start(hash_state.cast());
                }
                state.len = 0;
                state.flags = write_flags;
                file_format = super::host::write_file_format(buffer, args);
                let mut output = bytes;
                let mac = file_format == super::WRITE_EOL_MAC;
                line = start;
                #[cfg(unix)]
                let streamed_large_file = if !checking_conversion
                    && !undo_file
                    && write_flags == 0
                    && state.iconv as usize == usize::MAX
                    && state.fd >= 0
                    && !mac
                    && start <= end
                    && reovim_storage::large_file::is_active(buffer)
                {
                    // Flush any buffered header bytes (e.g. BOM) before streaming directly to `fd`.
                    let mut flush_ok = true;
                    if state.len > 0 {
                        let remaining = state.len;
                        if buf_write_bytes(&mut state) == 0 {
                            end = 0;
                            flush_ok = false;
                        } else {
                            characters = characters.wrapping_add(i64::from(remaining - state.len));
                            flush_ok = state.len == 0;
                        }
                    }
                    if !flush_ok {
                        end == 0
                    } else {
                        let omit_last_eol = (binary != 0
                            || load::<i32>(buffer, super::BUFFER_FIXEOL) == 0)
                            && ((binary != 0
                                && end
                                    == load::<i32>(
                                        buffer,
                                        crate::value::window::BUFFER_NOEOL_LINE,
                                    ))
                                || (end == load::<i32>(buffer, crate::value::window::BUF_LINES)
                                    && load::<i32>(buffer, crate::value::window::BUFFER_EOL) == 0));
                        // Flush any dirty cached current line (`ML_LINE_DIRTY`) into `LargeFileStore`
                        // before streaming directly from its piece-table spans.
                        reovim_storage::memline::sync_dirty_large_file_line(buffer);
                        let want_dos = file_format == super::WRITE_EOL_DOS;
                        match reovim_storage::large_file::stream_write_fd(
                            buffer,
                            state.fd,
                            start,
                            end,
                            want_dos,
                            omit_last_eol,
                        ) {
                            Some(Ok(written_bytes)) => {
                                characters = characters.wrapping_add(written_bytes as i64);
                                line = end + 1;
                                if omit_last_eol {
                                    no_eol = true;
                                }
                                true
                            }
                            Some(Err(())) => {
                                end = 0;
                                true
                            }
                            None => false,
                        }
                    }
                } else {
                    false
                };
                #[cfg(not(unix))]
                let streamed_large_file = false;
                while !streamed_large_file && line <= end {
                    let input = eval_retired::reovim_buffer_get_line(buffer, line);
                    let mut rest = CStr::from_ptr(input.cast()).to_bytes();
                    if undo_file {
                        super::host::write_hash_update(hash_state.cast(), input, rest.len() + 1);
                    }
                    while !rest.is_empty() {
                        WRITE_COPY_OPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let count = rest.len().min((size - state.len) as usize);
                        // SAFETY: `output` is `bytes + state.len` and `state.len < size`, so `count`
                        // bytes fit in the `size`-byte write buffer, which never aliases the line.
                        let chunk = std::slice::from_raw_parts_mut(output, count);
                        chunk.copy_from_slice(&rest[..count]);
                        if mac {
                            chunk.iter_mut().for_each(|b| {
                                *b = match *b {
                                    b'\n' => 0,
                                    b'\r' => b'\n',
                                    other => other,
                                }
                            });
                        } else {
                            chunk
                                .iter_mut()
                                .for_each(|b| *b = if *b == b'\n' { 0 } else { *b });
                        }
                        rest = &rest[count..];
                        output = output.add(count);
                        state.len += count as i32;
                        if state.len != size {
                            continue;
                        }
                        if buf_write_bytes(&mut state) == 0 {
                            end = 0;
                            break;
                        }
                        characters = characters.wrapping_add(i64::from(size - state.len));
                        output = bytes.add(state.len as usize);
                        state.start_line = line;
                    }
                    if end == 0
                        || (line == end
                            && (binary != 0 || load::<i32>(buffer, super::BUFFER_FIXEOL) == 0)
                            && ((binary != 0
                                && line
                                    == load::<i32>(
                                        buffer,
                                        crate::value::window::BUFFER_NOEOL_LINE,
                                    ))
                                || (line == load::<i32>(buffer, crate::value::window::BUF_LINES)
                                    && load::<i32>(buffer, crate::value::window::BUFFER_EOL) == 0)))
                    {
                        line += 1;
                        no_eol = true;
                        break;
                    }
                    if file_format == super::WRITE_EOL_UNIX {
                        *output = b'\n';
                        output = output.add(1);
                    } else {
                        *output = b'\r';
                        output = output.add(1);
                        if file_format == super::WRITE_EOL_DOS {
                            state.len += 1;
                            if state.len == size {
                                if buf_write_bytes(&mut state) == 0 {
                                    end = 0;
                                    break;
                                }
                                characters = characters.wrapping_add(i64::from(size - state.len));
                                output = bytes.add(state.len as usize);
                            }
                            *output = b'\n';
                            output = output.add(1);
                        }
                    }
                    state.len += 1;
                    if state.len == size {
                        if buf_write_bytes(&mut state) == 0 {
                            end = 0;
                            break;
                        }
                        characters = characters.wrapping_add(i64::from(size - state.len));
                        output = bytes.add(state.len as usize);
                        super::host::buffer_poll();
                        if *super::host::buffer_interrupt() {
                            end = 0;
                            break;
                        }
                    }
                    line += 1;
                }
                if state.len > 0 && end > 0 {
                    let remaining = state.len;
                    if buf_write_bytes(&mut state) == 0 {
                        end = 0;
                    }
                    characters = characters.wrapping_add(i64::from(remaining - state.len));
                }
                if end != 0 && state.len > 0 {
                    state.conversion_error = 1;
                    state.error_line = end;
                    end = 0;
                }
                if load::<i32>(buffer, super::BUFFER_FIXEOL) == 0
                    && load::<i32>(buffer, crate::value::window::BUFFER_EOF) != 0
                {
                    super::host::write_bytes_native(state.fd, c"\x1a".as_ptr().cast_mut().cast(), 1);
                }
                if !checking_conversion || end == 0 {
                    break;
                }
                checking_conversion = false;
            }
            if !checking_conversion {
                let fsync = load::<i32>(buffer, super::CLEANUP_B_P_FS);
                if (if fsync >= 0 {
                    fsync
                } else {
                    *super::WRITE_FSYNC_ENABLED
                }) != 0
                {
                    let sync_error = super::host::write_fsync(descriptor);
                    if sync_error != 0 && sync_error != super::WRITE_SYNC_UNSUPPORTED && !device {
                        error = reovim_bufwrite_set_err_arg(super::host::write_error_text(1), sync_error);
                        end = 0;
                    }
                }
                if !backup_copy && super::HAS_FILE_XATTR {
                    super::host::copy_file_xattr(backup, destination);
                }
                #[cfg(unix)]
                if !backup.is_null() && !backup_copy {
                    let mut info_storage = core::mem::MaybeUninit::<[usize; 64]>::uninit();
                    let info = info_storage.as_mut_ptr().cast::<c_void>();
                    if !super::host::file_info(destination, info.cast())
                        || load::<u64>(info, super::FILE_INFO_UID)
                            != load::<u64>(old_info, super::FILE_INFO_UID)
                        || load::<u64>(info, super::FILE_INFO_GID)
                            != load::<u64>(old_info, super::FILE_INFO_GID)
                    {
                        super::host::set_descriptor_owner(
                            descriptor,
                            load(old_info, super::FILE_INFO_UID),
                            load(old_info, super::FILE_INFO_GID),
                        );
                        if permissions >= 0 {
                            super::host::set_permissions(destination, permissions);
                        }
                    }
                    buf_set_file_id(buffer);
                } else if !load::<bool>(buffer, super::BUFFER_FILE_ID_VALID) {
                    buf_set_file_id(buffer);
                }
                let close_error = super::host::write_close_descriptor(descriptor);
                if close_error != 0 {
                    error.set_translated(Some(c"E512: Close failed: %s"), Some(close_error));
                    end = 0;
                }
                #[cfg(unix)]
                if made_writable {
                    permissions &= !0o200;
                }
                if permissions >= 0 {
                    super::host::set_permissions(destination, permissions);
                }
                #[cfg(unix)]
                let has_cow_temp = cow_temp.is_some();
                #[cfg(not(unix))]
                let has_cow_temp = false;
                if !backup_copy && !has_cow_temp {
                    super::host::set_file_acl(destination, acl);
                }
                #[cfg(unix)]
                if let Some(mut tmp) = cow_temp.take() {
                    use std::os::unix::ffi::OsStrExt;
                    let tmp_path = tmp.as_path().to_path_buf();
                    let dst_path = std::path::Path::new(std::ffi::OsStr::from_bytes(
                        CStr::from_ptr(filename.cast()).to_bytes(),
                    ));
                    if end != 0 {
                        if cow_copy_back {
                            // Preserve symlink or hardlink (nlink > 1) by isolating the backing
                            // file fd first and copying temp contents back into the existing inode.
                            let copy_ok =
                                reovim_storage::large_file::isolate_backing_file(buffer, &tmp_path)
                                    && (|| -> std::io::Result<()> {
                                        let mut src = std::fs::File::open(&tmp_path)?;
                                        let mut dst = std::fs::OpenOptions::new()
                                            .write(true)
                                            .truncate(true)
                                            .open(dst_path)?;
                                        std::io::copy(&mut src, &mut dst)?;
                                        Ok(())
                                    })()
                                    .is_ok();
                            if copy_ok {
                                if made_writable && let Some(orig_mode) = cow_orig_mode {
                                    use std::os::unix::fs::PermissionsExt;
                                    let _ = std::fs::set_permissions(
                                        dst_path,
                                        std::fs::Permissions::from_mode(orig_mode),
                                    );
                                }
                                if !backup_copy {
                                    super::host::set_file_acl(filename, acl);
                                }
                            } else {
                                // Never delete `tmp_path` if copy-back fails mid-write (e.g. ENOSPC)
                                // so the user's written data stays recoverable on disk.
                                tmp.disarm();
                                end = 0;
                            }
                        } else {
                            if let Some(orig_mode) = cow_orig_mode {
                                use std::os::unix::fs::PermissionsExt;
                                let _ = std::fs::set_permissions(
                                    &tmp_path,
                                    std::fs::Permissions::from_mode(orig_mode),
                                );
                            }
                            if std::fs::rename(&tmp_path, dst_path).is_ok() {
                                tmp.disarm();
                                if !backup_copy {
                                    super::host::set_file_acl(filename, acl);
                                }
                                buf_set_file_id(buffer);
                            } else {
                                end = 0;
                            }
                        }
                    }
                } else if destination != filename {
                    if end != 0 && super::host::write_character_convert(encoding, destination, filename) == 0 {
                        state.conversion_error = 1;
                        end = 0;
                    }
                    super::host::remove_file(destination);
                    crate::allocation::xfree(destination.cast());
                }
                #[cfg(not(unix))]
                if destination != filename {
                    if end != 0 && super::host::write_character_convert(encoding, destination, filename) == 0 {
                        state.conversion_error = 1;
                        end = 0;
                    }
                    super::host::remove_file(destination);
                    crate::allocation::xfree(destination.cast());
                }
            }
            if end == 0 {
                if error.message.is_null() {
                    if state.conversion_error != 0 {
                        if state.error_line == 0 {
                            error.set_translated(
                                Some(CStr::from_ptr(super::host::write_error_text(2).cast())),
                                None,
                            );
                        } else {
                            let message = crate::allocation::xmalloc(300).cast::<u8>();
                            error = WriteError {
                                number: ptr::null(),
                                message,
                                argument: 0,
                                allocated: true,
                            };
                            super::host::write_conversion_error_line(
                                core::slice::from_raw_parts_mut(message, 300),
                                state.error_line,
                            );
                        }
                    } else {
                        error.set_translated(
                            Some(CStr::from_ptr(
                                super::host::write_error_text(if *super::host::buffer_interrupt() { 0 } else { 3 })
                                    .cast(),
                            )),
                            None,
                        );
                    }
                }
                if !backup.is_null() {
                    if backup_copy {
                        if *super::host::buffer_interrupt() {
                            super::host::write_interrupt_message();
                        }
                        if super::host::copy_file(backup, filename) == 0 {
                            end = 1;
                        }
                    } else if eval_retired::vim_rename(backup, filename) == 0 {
                        end = 1;
                    }
                }
                break 'operation false;
            }
            line -= start;
            *super::host::no_wait_return() -= 1;
            #[cfg(not(unix))]
            {
                filename = short_name;
            }
            if !filtering {
                eval_retired::reovim_write_quoted_name(1025, buffer, filename);
                let mut space = false;
                if state.conversion_error != 0 {
                    write_message_append(c" CONVERSION ERROR");
                    space = true;
                    if state.error_line != 0 {
                        super::host::write_message_conversion_line(
                            core::slice::from_raw_parts_mut(super::IO_BUFFER, 1024),
                            state.error_line,
                        );
                    }
                } else if not_converted {
                    write_message_append(c"[NOT converted]");
                    space = true;
                } else if converted {
                    write_message_append(c"[converted]");
                    space = true;
                }
                if device {
                    write_message_append(c"[Device]");
                    space = true;
                } else if new_file {
                    write_message_append(c"[New]");
                    space = true;
                }
                if no_eol {
                    write_message_append(c"[noeol]");
                    space = true;
                }
                if eval_retired::msg_add_fileformat(file_format) {
                    space = true;
                }
                eval_retired::reovim_write_message_counts(space, line, characters);
                if !super::host::write_shortmessage(super::SHORTMESS_WRITE_FLAG) {
                    let abbreviated = super::host::write_shortmessage(super::SHORTMESS_ABBREVIATION_FLAG);
                    write_message_append(if append {
                            if abbreviated { c" [a]" } else { c" appended" }
                        } else if abbreviated {
                            c" [w]"
                        } else {
                            c" written"
                        },
                    );
                }
                super::host::fileinfo_keep_message(super::host::write_message_success());
            }
            if reset_changed
                && whole
                && !append
                && state.conversion_error == 0
                && (overwriting
                    || CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                        .to_bytes()
                        .contains(&b'+'))
            {
                super::host::unchanged_buffer_full(buffer, true, false);
                let tick = (*field::<Value>(buffer, crate::value::window::BUFFER_TICK_VALUE))
                    .data
                    .number;
                if load::<i64>(buffer, crate::value::window::BUFFER_LAST_TICK).wrapping_add(1)
                    == tick
                {
                    *field::<i64>(buffer, crate::value::window::BUFFER_LAST_TICK) = tick;
                }
                super::host::write_undo_unchanged(buffer);
                super::host::write_undo_save_number(buffer);
            }
            if overwriting {
                super::host::memline_timestamp(buffer);
                *field::<i32>(buffer, crate::value::window::BUFFER_FLAGS) &= if append {
                    !crate::value::window::BUFFER_NEW_FLAG
                } else {
                    !super::BUFFER_WRITE_MASK
                };
            }
            if **super::WRITE_PATCH_MODE != 0 && do_backup {
                let original = eval_retired::modname(filename, *super::WRITE_PATCH_MODE, false);
                if !backup.is_null() {
                    if original.is_null() {
                        super::host::write_patch_error(0);
                    } else if !super::host::file_exists(original) {
                        eval_retired::vim_rename(backup, original);
                        crate::allocation::xfree(backup.cast());
                        backup = ptr::null_mut();
                        #[cfg(unix)]
                        {
                            super::host::set_file_times(
                                original,
                                load::<i64>(old_info, super::FILE_INFO_ACCESS_SECONDS) as f64,
                                load::<i64>(
                                    old_info,
                                    crate::value::window::FILE_INFO_MODIFIED_SECONDS,
                                ) as f64,
                            );
                        }
                    }
                } else {
                    let empty_fd = if original.is_null() {
                        -1
                    } else {
                        super::host::open_file(
                            original,
                            super::WRITE_PATCH_OPEN_FLAGS,
                            if permissions < 0 {
                                0o666
                            } else {
                                permissions & 0o777
                            },
                        )
                    };
                    if empty_fd < 0 {
                        super::host::write_patch_error(1);
                    } else {
                        super::host::close_file(empty_fd);
                    }
                }
                if !original.is_null() {
                    super::host::set_permissions(original, super::host::get_permissions(filename) & 0o777);
                    crate::allocation::xfree(original.cast());
                }
            }
            if *super::KEEP_BACKUP == 0
                && !backup.is_null()
                && state.conversion_error == 0
                && super::host::remove_file(backup) != 0
            {
                super::host::write_patch_error(2);
            }
            true
        };
        if !success {
            *super::host::no_wait_return() -= 1;
        }
        *field::<bool>(buffer, crate::value::window::BUFFER_SAVING) = false;
        crate::allocation::xfree(backup.cast());
        if bytes != small {
            crate::allocation::xfree(bytes.cast());
        }
        crate::allocation::xfree(free_encoding.cast());
        crate::allocation::xfree(state.converted.cast());
        if state.iconv as usize != usize::MAX {
            eval_retired::reovim_write_iconv_close(state.iconv);
        }
        super::host::write_free_acl(acl);
        if !error.message.is_null() {
            eval_retired::reovim_write_quoted_name(
                925,
                buffer,
                if cfg!(unix) { filename } else { short_name },
            );
            emit_err(&error);
            status = 0;
            if end == 0 {
                super::host::write_damage_warning();
                if super::host::file_info(filename, old_info.cast()) {
                    eval_retired::reovim_write_store_file_info(buffer, old_info);
                    *field::<i64>(buffer, crate::value::window::READ_MTIME) =
                        load(buffer, crate::value::window::BUFFER_MODIFIED_SECONDS);
                    *field::<i64>(buffer, crate::value::window::READ_MTIME_NS) =
                        load(buffer, crate::value::window::BUFFER_MODIFIED_NANOSECONDS);
                }
            }
        }
        reovim_base::editor_globals::set_msg_scroll(saved_scroll);
        if status == 1 && undo_file {
            let mut hash = core::mem::MaybeUninit::<[u8; 32]>::uninit();
            super::host::write_hash_finish(hash_state.cast(), hash.as_mut_ptr().cast());
            super::host::write_undo(buffer, hash.as_mut_ptr().cast());
        }
        if !super::host::write_should_abort(status) {
            buf_write_do_post_autocmds(buffer,
                filename,
                args,
                append,
                filtering,
                reset_changed,
                whole,
            );
            if super::host::script_aborting() {
                status = 0;
            }
        }
        *super::host::buffer_interrupt().cast_mut() |= previous_interrupt;
        status
    }
}
export!(entry "buf_write", buf_write_entry, reovim_buf_write, buf_write, (buffer:*mut c_void,filename:*mut u8,short_name:*mut u8,start:i32,end:i32,args:*mut c_void,append:bool,force:bool,reset_changed:bool,filtering:bool)->i32);

/// Retired `tests/window_layout.c`: `struct bw_info` and `Error_T` of `bufwrite.c`.
#[cfg(test)]
mod write_layout_tests {
    use super::{WriteBuffer, WriteError};
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn native_write_layouts() {
        assert_eq!(
            [
                size_of::<WriteBuffer>(),
                align_of::<WriteBuffer>(),
                offset_of!(WriteBuffer, fd),
                offset_of!(WriteBuffer, buffer),
                offset_of!(WriteBuffer, len),
                offset_of!(WriteBuffer, flags),
                offset_of!(WriteBuffer, first),
                offset_of!(WriteBuffer, converted),
                offset_of!(WriteBuffer, capacity),
                offset_of!(WriteBuffer, conversion_error),
                offset_of!(WriteBuffer, error_line),
                offset_of!(WriteBuffer, start_line),
                offset_of!(WriteBuffer, iconv)
            ],
            [72, 8, 0, 8, 16, 20, 24, 32, 40, 48, 52, 56, 64]
        );
        assert_eq!(
            [
                size_of::<WriteError>(),
                align_of::<WriteError>(),
                offset_of!(WriteError, number),
                offset_of!(WriteError, message),
                offset_of!(WriteError, argument),
                offset_of!(WriteError, allocated)
            ],
            [24, 8, 0, 8, 16, 20]
        );
    }

    #[test]
    fn make_bom_bytes_covers_latin1_utf8_and_utf16_utf32() {
        let mut buf = [0u8; 4];
        assert_eq!(super::make_bom_bytes(&mut buf, 0), 0);
        assert_eq!(super::make_bom_bytes(&mut buf, super::FIO_LATIN1), 0);
        assert_eq!(super::make_bom_bytes(&mut buf, super::FIO_UTF8), 3);
        assert_eq!(&buf[..3], &[0xef, 0xbb, 0xbf]);
        assert_eq!(super::make_bom_bytes(&mut buf, super::FIO_UCS2), 2);
        assert_eq!(&buf[..2], &[0xfe, 0xff]);
        assert_eq!(
            super::make_bom_bytes(&mut buf, super::FIO_UCS2 | super::FIO_ENDIAN_L),
            2
        );
        assert_eq!(&buf[..2], &[0xff, 0xfe]);
        assert_eq!(super::make_bom_bytes(&mut buf, super::FIO_UCS4), 4);
        assert_eq!(&buf[..4], &[0x00, 0x00, 0xfe, 0xff]);
        assert_eq!(
            super::make_bom_bytes(&mut buf, super::FIO_UCS4 | super::FIO_ENDIAN_L),
            4
        );
        assert_eq!(&buf[..4], &[0xff, 0xfe, 0x00, 0x00]);
    }

    #[test]
    fn convert_utf8_to_latin1_and_wide_handle_multibyte_truncation_and_errors() {
        let mut latin = "a\u{00e9}\n\u{2603}".as_bytes().to_vec();
        let (mut line, mut err, mut err_line) = (1, 0, 0);
        let (consumed, written) = super::convert_utf8_to_latin1_in_place(
            &mut latin,
            super::FIO_LATIN1,
            &mut line,
            &mut err,
            &mut err_line,
        );
        assert_eq!(consumed, "a\u{00e9}\n\u{2603}".len());
        assert_eq!(&latin[..written], &[b'a', 0xe9, b'\n', b'?']);
        assert_eq!((line, err, err_line), (2, 1, 2));

        // Truncated 3-byte UTF-8 sequence at end stops before the incomplete lead byte.
        let mut trunc = b"hi\xe2\x82".to_vec();
        let (mut l2, mut e2, mut el2) = (1, 0, 0);
        let (c2, w2) = super::convert_utf8_to_latin1_in_place(
            &mut trunc,
            super::FIO_LATIN1,
            &mut l2,
            &mut e2,
            &mut el2,
        );
        assert_eq!((c2, w2), (2, 2));

        // UTF-16LE with BMP + supplementary U+1F600 + capacity overflow check.
        let src = "A😀".as_bytes();
        let mut dst = [0u8; 6];
        let (mut l3, mut e3, mut el3) = (1, 0, 0);
        let res = super::convert_utf8_to_wide(
            src,
            &mut dst,
            super::FIO_UTF16 | super::FIO_ENDIAN_L,
            &mut l3,
            &mut e3,
            &mut el3,
        );
        assert_eq!(res, Some((src.len(), 6)));
        assert_eq!(&dst, &[0x41, 0x00, 0x3d, 0xd8, 0x00, 0xde]);
        assert_eq!(e3, 0);

        let mut tiny = [0u8; 4];
        assert_eq!(
            super::convert_utf8_to_wide(
                src,
                &mut tiny,
                super::FIO_UTF16 | super::FIO_ENDIAN_L,
                &mut l3,
                &mut e3,
                &mut el3,
            ),
            None
        );

        assert_eq!(super::classify_write_error_kind(true, 1), 0);
        assert_eq!(super::classify_write_error_kind(true, 0), 1);
        assert_eq!(super::classify_write_error_kind(false, -2), 2);
        assert_eq!(super::classify_write_error_kind(false, 0), 3);

        assert!(!super::apply_backupcopy_break_flags(
            super::super::BACKUPCOPY_BREAK_SYMLINK,
            true,
            false,
            1,
            true,
        ));
        assert!(!super::apply_backupcopy_break_flags(
            super::super::BACKUPCOPY_BREAK_HARDLINK,
            true,
            true,
            2,
            true,
        ));
        assert!(super::apply_backupcopy_break_flags(
            super::super::BACKUPCOPY_BREAK_HARDLINK,
            true,
            true,
            1,
            true,
        ));
    }
}
