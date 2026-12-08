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

/// Owned write-buffer state with RAII cleanup of conversion buffers and `iconv` handle.
struct WriteBuffer {
    fd: i32,
    buffer: Vec<u8>,
    len: usize,
    flags: i32,
    first: bool,
    converted: Vec<u8>,
    conversion_error: i32,
    error_line: i32,
    start_line: i32,
    iconv: *mut c_void,
}

impl WriteBuffer {
    fn new(capacity: usize) -> Self {
        Self {
            fd: -1,
            buffer: vec![0u8; capacity],
            len: 0,
            flags: 0,
            first: false,
            converted: Vec::new(),
            conversion_error: 0,
            error_line: 0,
            start_line: 0,
            iconv: usize::MAX as *mut c_void,
        }
    }

    #[inline]
    fn capacity(&self) -> usize {
        self.buffer.len()
    }

    #[inline]
    fn push_byte(&mut self, byte: u8) {
        self.buffer[self.len] = byte;
        self.len += 1;
    }

    #[inline]
    fn shift_remaining(&mut self, consumed: usize, remaining: usize) {
        if remaining > 0 {
            self.buffer.copy_within(consumed..consumed + remaining, 0);
        }
        self.len = remaining;
    }
}

impl Drop for WriteBuffer {
    fn drop(&mut self) {
        if self.iconv as usize != usize::MAX {
            // SAFETY: `self.iconv` was opened by `reovim_my_iconv_open` and is owned by `WriteBuffer`.
            unsafe {
                eval_retired::reovim_write_iconv_close(self.iconv);
            }
            self.iconv = usize::MAX as *mut c_void;
        }
    }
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

enum ConvertedSlice {
    Buffer(usize),
    Converted(usize),
}

fn buf_write_convert_with_iconv(
    state: &mut WriteBuffer,
    src_in_converted: bool,
    src_len: usize,
) -> Option<(usize, usize)> {
    let mut prefix_written = 0;
    if state.first {
        let (_, _, reset_written, _) = eval_retired::reovim_buffer_iconv_native(
            state.iconv,
            eval_retired::IconvInput::Reset,
            &mut state.converted,
        );
        prefix_written = reset_written;
        state.first = false;
    }
    let (result, consumed, written, incomplete) = if src_in_converted {
        eval_retired::reovim_buffer_iconv_native(
            state.iconv,
            eval_retired::IconvInput::InPlace(src_len),
            &mut state.converted[prefix_written..],
        )
    } else {
        eval_retired::reovim_buffer_iconv_native(
            state.iconv,
            eval_retired::IconvInput::Slice(&state.buffer[..src_len]),
            &mut state.converted[prefix_written..],
        )
    };
    if result == usize::MAX && !incomplete {
        state.conversion_error = 1;
        return None;
    }
    Some((consumed, prefix_written + written))
}

fn buf_write_convert_builtin(state: &mut WriteBuffer) -> (usize, ConvertedSlice) {
    let flags = state.flags;
    let total = state.len;
    if flags & (FIO_UCS4 | FIO_UTF16 | FIO_UCS2 | FIO_LATIN1) == 0 {
        return (total, ConvertedSlice::Buffer(total));
    }
    if flags & FIO_LATIN1 != 0 {
        let (consumed, written) = convert_utf8_to_latin1_in_place(
            &mut state.buffer[..total],
            flags,
            &mut state.start_line,
            &mut state.conversion_error,
            &mut state.error_line,
        );
        (consumed, ConvertedSlice::Buffer(written))
    } else {
        let Some((consumed, written)) = convert_utf8_to_wide(
            &state.buffer[..total],
            &mut state.converted,
            flags,
            &mut state.start_line,
            &mut state.conversion_error,
            &mut state.error_line,
        ) else {
            return (0, ConvertedSlice::Buffer(total));
        };
        (consumed, ConvertedSlice::Converted(written))
    }
}

fn buf_write_bytes(state: &mut WriteBuffer) -> i32 {
    let old_len = state.len;
    let (consumed, output) = if state.flags & FIO_NOCONVERT == 0 {
        let (mut consumed, mut out) = buf_write_convert_builtin(state);
        if state.iconv as usize != usize::MAX {
            let (src_in_conv, src_len) = match out {
                ConvertedSlice::Buffer(n) => (false, n),
                ConvertedSlice::Converted(n) => (true, n),
            };
            let Some((iconv_consumed, iconv_written)) =
                buf_write_convert_with_iconv(state, src_in_conv, src_len)
            else {
                return 0;
            };
            consumed = iconv_consumed;
            out = ConvertedSlice::Converted(iconv_written);
        }
        (consumed, out)
    } else {
        (old_len, ConvertedSlice::Buffer(old_len))
    };
    let remaining = old_len.saturating_sub(consumed);
    let out_slice = match output {
        ConvertedSlice::Buffer(n) => &state.buffer[..n],
        ConvertedSlice::Converted(n) => &state.converted[..n],
    };
    if state.fd >= 0 {
        let written = super::host::write_bytes_native(state.fd, out_slice);
        if written < out_slice.len() as i32 {
            state.len = remaining;
            return 0;
        }
    }
    state.shift_remaining(consumed, remaining);
    1
}

/// Owned write error state replacing the legacy C `Error_T` struct and manual `xmalloc`/`xfree`.
#[derive(Debug, Default, PartialEq, Eq)]
struct WriteError {
    number: Option<&'static str>,
    message: Option<std::borrow::Cow<'static, str>>,
    argument: i32,
}

impl WriteError {
    fn clear(&mut self) {
        self.number = None;
        self.message = None;
        self.argument = 0;
    }

    #[inline]
    fn has_message(&self) -> bool {
        self.message.is_some()
    }

    fn set_numbered(&mut self, number: &'static str, message: &'static str) {
        self.number = Some(number);
        self.message = Some(std::borrow::Cow::Borrowed(message));
        self.argument = 0;
    }

    fn set_owned(&mut self, message: String) {
        self.number = None;
        self.message = Some(std::borrow::Cow::Owned(message));
        self.argument = 0;
    }

    fn set_translated(&mut self, text: Option<&CStr>, argument: Option<i32>) {
        let Some(text) = text else {
            self.clear();
            return;
        };
        self.number = None;
        self.message = Some(std::borrow::Cow::Owned(text.to_string_lossy().into_owned()));
        self.argument = argument.unwrap_or(0);
    }
}

fn emit_err(error: &WriteError) {
    let kind = classify_write_error_kind(error.number.is_some(), error.argument);
    let num_str = error.number.unwrap_or("");
    let msg_str = error.message.as_deref().unwrap_or("");
    let err_ptr = crate::runtime_rs::uv::error::UvError(error.argument).message_ptr();
    // SAFETY: `IO_BUFFER` and `UvError::message_ptr` are valid NUL-terminated C strings on the main thread.
    let (io_str, err_str) = unsafe {
        let io_str = if super::IO_BUFFER.is_null() {
            ""
        } else {
            CStr::from_ptr(super::IO_BUFFER.cast())
                .to_str()
                .unwrap_or("")
        };
        let err_str = if err_ptr.is_null() {
            ""
        } else {
            CStr::from_ptr(err_ptr.cast()).to_str().unwrap_or("")
        };
        (io_str, err_str)
    };
    super::host::emit_write_error(kind, num_str, msg_str, io_str, err_str);
}
#[allow(clippy::too_many_arguments)]
fn get_fileinfo_os(
    filename: Option<&CStr>,
    previous_info: &mut crate::filesystem::Stat,
    overwriting: bool,
    permissions: &mut i32,
    device: &mut bool,
    new_file: &mut bool,
    error: &mut WriteError,
) -> i32 {
    #[cfg(unix)]
    {
        const TYPE_MASK: u64 = 0o170000;
        const S_IFREG: u64 = 0o100000;
        const S_IFDIR: u64 = 0o040000;
        const S_IFBLK: u64 = 0o060000;
        let Some(fname) = filename else {
            error.set_numbered("E503", super::host::write_error_message(0));
            return 0;
        };
        match crate::runtime_rs::uv::fs::stat(fname) {
            Ok(stat) => {
                let ftype = stat.mode & TYPE_MASK;
                if ftype == S_IFBLK {
                    error.set_numbered("E503", super::host::write_error_message(0));
                    return 0;
                }
                if ftype != S_IFREG && ftype != S_IFDIR {
                    *device = true;
                    *new_file = true;
                    *permissions = -1;
                } else {
                    *permissions = stat.mode as i32;
                    if *permissions < 0 {
                        *new_file = true;
                    } else if stat.is_dir() {
                        error.set_numbered("E502", super::host::write_error_message(1));
                        return 0;
                    }
                    if overwriting {
                        *previous_info = stat;
                    }
                }
            }
            Err(err) => {
                *permissions = err.0;
                *new_file = true;
                if overwriting {
                    *previous_info = crate::filesystem::Stat::default();
                }
            }
        }
        1
    }
    #[cfg(not(unix))]
    {
        let fname_ptr = filename.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast::<u8>());
        // SAFETY: `fname_ptr` is null or a valid NUL-terminated path and `previous_info` is writable `Stat` storage.
        unsafe {
            let kind = if fname_ptr.is_null() {
                super::NODE_OTHER
            } else {
                super::host::node_type(fname_ptr) as u8 as i8 as i32
            };
            let mut error_kind = None;
            if kind == super::NODE_OTHER {
                error_kind = Some(0);
            } else if kind == super::NODE_WRITABLE {
                *device = true;
                *new_file = true;
                *permissions = -1;
            } else {
                *permissions = super::host::get_permissions(fname_ptr);
                if *permissions < 0 {
                    *new_file = true;
                } else if super::host::is_directory(fname_ptr) {
                    error_kind = Some(1);
                }
                if error_kind.is_none() && overwriting {
                    super::host::file_info(fname_ptr, previous_info);
                }
            }
            if let Some(kind) = error_kind {
                error.set_numbered(
                    if kind == 0 { "E503" } else { "E502" },
                    super::host::write_error_message(kind),
                );
                return 0;
            }
            1
        }
    }
}
fn check_mtime(
    live_buf: reovim_base::typed_refs::LiveBuffer<'_>,
    info: &crate::filesystem::Stat,
) -> i32 {
    use reovim_base::typed_refs::buf;
    let seconds = live_buf.read(buf::MTIME_READ);
    let (sec, nsec) = info.modified_time();
    #[cfg(target_os = "linux")]
    const SLOP: u64 = 1;
    #[cfg(not(target_os = "linux"))]
    const SLOP: u64 = 0;
    if seconds != 0 && (nsec != live_buf.read(buf::MTIME_READ_NS) || sec.abs_diff(seconds) > SLOP) {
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
fn buf_get_backup_name(
    filename_cstr: Option<&CStr>,
    directories: Option<&mut *mut u8>,
    no_dot: bool,
    extension_cstr: Option<&CStr>,
) -> *mut u8 {
    let Some(directories) = directories else {
        return ptr::null_mut();
    };
    let filename = filename_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let extension = extension_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    // SAFETY: `filename`/`extension` are null or NUL-terminated and `directories` points into a NUL-terminated `'backupdir'` option string.
    unsafe {
        let length = crate::options::reovim_copy_option_part(
            directories as *mut *mut u8,
            super::IO_BUFFER,
            1024,
            c",".as_ptr().cast_mut().cast(),
        );
        let end = super::IO_BUFFER.add(length);
        let io_cstr = CStr::from_ptr(super::IO_BUFFER.cast());
        if **directories == 0 && !crate::runtime_rs::uv::fs::stat(io_cstr).is_ok_and(|s| s.is_dir())
        {
            let mut failed = ptr::null_mut();
            let result = super::host::mkdir_backup(io_cstr, &mut failed);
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
        if length > 1
            && crate::paths::native::is_after_pathsep_slice(
                core::slice::from_raw_parts(super::IO_BUFFER, length),
                length,
            )
            && *end.sub(1) == *end.sub(2)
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
export!(
    entry_custom "buf_get_backup_name",
    buf_get_backup_name_entry,
    (filename: *mut u8, directories: *mut *mut u8, no_dot: bool, extension: *mut u8) -> *mut u8,
    {
        // SAFETY: Caller passes null or NUL-terminated paths and a writable directory cursor on the main thread.
        let (fname, dirs, ext) = unsafe {
            (
                (!filename.is_null()).then(|| CStr::from_ptr(filename.cast())),
                directories.as_mut(),
                (!extension.is_null()).then(|| CStr::from_ptr(extension.cast())),
            )
        };
        buf_get_backup_name(fname, dirs, no_dot, ext)
    }
);

#[allow(clippy::too_many_arguments)]
fn get_fileinfo(
    buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    filename: Option<&CStr>,
    overwriting: bool,
    force: bool,
    previous_info: &mut crate::filesystem::Stat,
    permissions: &mut i32,
    device: &mut bool,
    new_file: &mut bool,
    readonly: &mut bool,
    error: &mut WriteError,
) -> i32 {
    if get_fileinfo_os(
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
        *readonly = !filename.is_some_and(super::host::file_is_writable);
        if !force && *readonly {
            // SAFETY: `buffer_cpoptions` returns a live NUL-terminated `cpo` option string on the main thread.
            let cpoption = unsafe {
                CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'W')
            };
            error.set_numbered(
                if cpoption { "E504" } else { "E505" },
                super::host::write_readonly_message(cpoption),
            );
            return 0;
        }
        if overwriting
            && !force
            && buffer.is_some_and(|live_buf| check_mtime(live_buf, previous_info) == 0)
        {
            return 0;
        }
    }
    1
}

#[allow(clippy::too_many_arguments)]
fn buf_write_do_post_autocmds(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    filename: Option<&CStr>,
    args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    append: bool,
    filtering: bool,
    reset_changed: bool,
    whole: bool,
) {
    if let Some(mut cur_buf) = super::host::curbuf_live_mut() {
        cur_buf.write(reovim_base::typed_refs::buf::NOEOL_LINE, 0);
    }
    let mut context = [0usize; 16];
    // SAFETY: `buffer` is a live `buf_T` and `context` is an aligned `aco_save_T` buffer on the main thread.
    unsafe {
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(
            context.as_mut_ptr().cast(),
            buffer.as_ptr(),
        );
    }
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
        if filtering && !append { None } else { filename },
        filename,
        super::host::curbuf_live(),
        args,
    );
    // SAFETY: Restores the `aco_save_T` context initialized by `reovim_buffer_prep_buffer` above.
    unsafe {
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(
            context.as_mut_ptr().cast(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn buf_write_do_autocmds(
    live_buf: reovim_base::typed_refs::LiveBuffer<'_>,
    filename: &mut *mut u8,
    short_name: &mut *mut u8,
    full_name: &mut *mut u8,
    short_name_cstr: Option<&CStr>,
    start: i32,
    end: &mut i32,
    live_args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    append: bool,
    filtering: bool,
    reset_changed: bool,
    overwriting: bool,
    whole: bool,
    original_start: reovim_base::Position,
    original_end: reovim_base::Position,
) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, buf};
    let mut buffer = live_buf.as_ptr();
    // SAFETY: `live_buf` is a live `buf_T`, `short_name_cstr` is a valid C string, and editor globals are accessed on the main thread.
    unsafe {
        let old_count = live_buf.read(buf::LINES);
        let saved_scroll = reovim_base::editor_globals::msg_scroll();
        let empty_memline = live_buf.read(buf::MEMFILE).is_null();
        let name = *short_name;
        let full_alias = *full_name == live_buf.read(buf::FULL_NAME);
        let short_alias = name == live_buf.read(buf::SFNAME);
        let filename_full_alias = *filename == live_buf.read(buf::FULL_NAME);
        let filename_short_alias = *filename == live_buf.read(buf::SFNAME);
        let mut context = [0usize; 16];
        crate::value::window::eval_retired::reovim_buffer_prep_buffer(
            context.as_mut_ptr().cast(),
            buffer,
        );
        let reference = BufferRef {
            buffer,
            number: live_buf.read(buf::NUMBER),
            free_count: *crate::upcalls_l2_storage::reovim_upcall_l2s_buffer_free_count(),
        };
        let mut did_command = false;
        let mut nofile_error = false;
        let name_cstr = short_name_cstr;
        if append {
            did_command = super::host::write_event(
                super::EVENT_FILEAPPENDCMD,
                name_cstr,
                name_cstr,
                super::host::curbuf_live(),
                live_args,
            );
            if !did_command {
                if overwriting && super::host::curbuf_live().is_some_and(bt_nofilename_live) {
                    nofile_error = true;
                } else {
                    super::host::write_event(
                        super::EVENT_FILEAPPENDPRE,
                        name_cstr,
                        name_cstr,
                        super::host::curbuf_live(),
                        live_args,
                    );
                }
            }
        } else if filtering {
            super::host::write_event(
                super::EVENT_FILTERWRITEPRE,
                None,
                name_cstr,
                super::host::curbuf_live(),
                live_args,
            );
        } else if reset_changed && whole {
            let was_changed =
                super::host::curbuf_live().is_some_and(super::host::is_buffer_changed);
            did_command = super::host::write_event(
                super::EVENT_BUFWRITECMD,
                name_cstr,
                name_cstr,
                super::host::curbuf_live(),
                live_args,
            );
            if did_command {
                if was_changed
                    && !super::host::curbuf_live().is_some_and(super::host::is_buffer_changed)
                {
                    super::host::write_undo_unchanged(*super::host::current_buf());
                    super::host::write_undo_save_number(*super::host::current_buf());
                }
            } else if overwriting && super::host::curbuf_live().is_some_and(bt_nofilename_live) {
                nofile_error = true;
            } else {
                super::host::write_event(
                    super::EVENT_BUFWRITEPRE,
                    name_cstr,
                    name_cstr,
                    super::host::curbuf_live(),
                    live_args,
                );
            }
        } else {
            did_command = super::host::write_event(
                super::EVENT_FILEWRITECMD,
                name_cstr,
                name_cstr,
                super::host::curbuf_live(),
                live_args,
            );
            if !did_command {
                if overwriting && super::host::curbuf_live().is_some_and(bt_nofilename_live) {
                    nofile_error = true;
                } else {
                    super::host::write_event(
                        super::EVENT_FILEWRITEPRE,
                        name_cstr,
                        name_cstr,
                        super::host::curbuf_live(),
                        live_args,
                    );
                }
            }
        }
        crate::value::window::eval_retired::reovim_buffer_restore_buffer(
            context.as_mut_ptr().cast(),
        );
        if !bufref_valid(&reference) {
            buffer = ptr::null_mut();
        }
        if buffer.is_null()
            || (LiveBuffer::from_raw(buffer).is_none_or(|b| b.read(buf::MEMFILE).is_null())
                && !empty_memline)
            || did_command
            || nofile_error
            || super::host::script_aborting()
        {
            if let Some(mut live_buf) = LiveBufferMut::from_raw(buffer)
                && super::host::command_flags_val() & crate::value::window::LOCK_MARKS_FLAG != 0
            {
                live_buf.write(buf::OP_START, original_start);
                live_buf.write(buf::OP_END, original_end);
            }
            *super::host::no_wait_return() -= 1;
            reovim_base::editor_globals::set_msg_scroll(saved_scroll);
            if nofile_error {
                let bt = LiveBuffer::from_raw(*super::host::current_buf())
                    .map_or(ptr::null(), |b| b.read(buf::BUFTYPE).cast_const());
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
                let Some(mut live_buf) = LiveBufferMut::from_raw(buffer) else {
                    return 1;
                };
                if overwriting {
                    super::host::memline_timestamp(live_buf.as_ref());
                    let flags = live_buf.read(buf::FLAGS);
                    live_buf.write(
                        buf::FLAGS,
                        flags
                            & if append {
                                !crate::value::window::BUFFER_NEW_FLAG
                            } else {
                                !super::BUFFER_WRITE_MASK
                            },
                    );
                }
                if reset_changed
                    && live_buf.read(buf::CHANGED) != 0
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
        let Some(live_buf) = LiveBuffer::from_raw(buffer) else {
            return 0;
        };
        let count = live_buf.read(buf::LINES);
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
            *full_name = live_buf.read(buf::FULL_NAME);
        }
        if short_alias {
            *short_name = live_buf.read(buf::SFNAME);
        }
        if filename_full_alias {
            *filename = live_buf.read(buf::FULL_NAME);
        }
        if filename_short_alias {
            *filename = live_buf.read(buf::SFNAME);
        }
        2
    }
}

#[allow(clippy::too_many_arguments)]
fn buf_write_make_backup(
    filename_cstr: &CStr,
    append: bool,
    old_info: &crate::filesystem::Stat,
    acl: *mut c_void,
    permissions: i32,
    backup_options: u32,
    readonly: bool,
    force: bool,
    copy: &mut bool,
    backup: &mut *mut u8,
    error: &mut WriteError,
) -> i32 {
    let filename = filename_cstr.as_ptr().cast_mut().cast::<u8>();
    // SAFETY: `filename_cstr` is a valid NUL-terminated path and `old_info`/`copy`/`backup` are valid references on the main thread.
    unsafe {
        if backup_options & super::BACKUPCOPY_YES != 0 || append {
            *copy = true;
        } else if backup_options & super::BACKUPCOPY_AUTO != 0 {
            let same_link = crate::runtime_rs::uv::fs::lstat(filename_cstr)
                .is_ok_and(|info| info.id() == old_info.id());
            if old_info.links > 1 || !same_link {
                *copy = true;
            } else {
                #[cfg(unix)]
                let directory_length = {
                    let bytes = filename_cstr.to_bytes();
                    bytes.len() - crate::paths::native::path_tail_slice(bytes).len()
                };
                #[cfg(not(unix))]
                let directory_length =
                    super::host::title_path_tail(filename).offset_from(filename) as usize;
                debug_assert!(directory_length < crate::value::window::PATH_SIZE);
                let mut temporary = vec![0u8; crate::value::window::PATH_SIZE];
                temporary[..directory_length]
                    .copy_from_slice(&filename_cstr.to_bytes()[..directory_length]);
                temporary[directory_length] = 0;
                let mut number = 4913;
                loop {
                    let digits = WindowDecimal::new(number);
                    fileinfo_append(
                        &mut temporary[directory_length..crate::value::window::PATH_SIZE],
                        digits.digits(),
                    );
                    let tmp_cstr = CStr::from_bytes_until_nul(&temporary).unwrap_or(c"");
                    if crate::runtime_rs::uv::fs::lstat(tmp_cstr).is_err() {
                        break;
                    }
                    number = number.wrapping_add(123);
                }
                let tmp_cstr = CStr::from_bytes_until_nul(&temporary).unwrap_or(c"");
                let descriptor =
                    crate::runtime_rs::uv::error::UvError::status(crate::runtime_rs::uv::fs::open(
                        tmp_cstr,
                        super::BACKUP_PROBE_OPEN_FLAGS,
                        permissions,
                    ));
                if descriptor < 0 {
                    *copy = true;
                } else {
                    #[cfg(unix)]
                    {
                        let old_uid = old_info.uid;
                        let old_gid = old_info.gid;
                        super::host::set_descriptor_owner(descriptor, old_uid, old_gid);
                        match crate::runtime_rs::uv::fs::stat(tmp_cstr) {
                            Ok(info)
                                if info.uid == old_uid
                                    && info.gid == old_gid
                                    && info.mode as i32 == permissions => {}
                            _ => {
                                *copy = true;
                            }
                        }
                    }
                    let _ = crate::runtime_rs::uv::fs::close(descriptor);
                    let _ = crate::runtime_rs::uv::fs::unlink(tmp_cstr);
                }
            }
        }
        #[cfg(unix)]
        if backup_options & (super::BACKUPCOPY_BREAK_SYMLINK | super::BACKUPCOPY_BREAK_HARDLINK)
            != 0
        {
            let link_stat = crate::runtime_rs::uv::fs::lstat(filename_cstr);
            let valid_link = link_stat.is_ok();
            let same_as_old = link_stat.is_ok_and(|info| info.id() == old_info.id());
            *copy = apply_backupcopy_break_flags(
                backup_options,
                valid_link,
                same_as_old,
                old_info.links,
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
                *backup = buf_get_backup_name(
                    Some(filename_cstr),
                    Some(&mut directories),
                    false,
                    (!extension.is_null()).then(|| CStr::from_ptr(extension.cast())),
                );
                if (*backup).is_null() {
                    allocation_error = true;
                    break;
                }
                let mut new_info = crate::filesystem::Stat::default();
                let mut valid_new_info = false;
                if let Ok(info) = crate::runtime_rs::uv::fs::stat(CStr::from_ptr((*backup).cast()))
                {
                    new_info = info;
                    valid_new_info = true;
                    if new_info.id() == old_info.id() {
                        crate::allocation::xfree((*backup).cast());
                        *backup = ptr::null_mut();
                    } else if *super::KEEP_BACKUP == 0 {
                        let name_length = CStr::from_ptr((*backup).cast()).to_bytes().len();
                        let extension_length = CStr::from_ptr(extension.cast()).to_bytes().len();
                        let replace =
                            (*backup).add(name_length.saturating_sub(1 + extension_length));
                        *replace = b'z';
                        while *replace > b'a'
                            && crate::runtime_rs::uv::fs::stat(CStr::from_ptr((*backup).cast()))
                                .is_ok()
                        {
                            *replace -= 1;
                        }
                        if *replace == b'a' {
                            crate::allocation::xfree((*backup).cast());
                            *backup = ptr::null_mut();
                        }
                    }
                }
                if !(*backup).is_null() {
                    let backup_cstr = CStr::from_ptr((*backup).cast());
                    let _ = crate::runtime_rs::uv::fs::unlink(backup_cstr);
                    if super::host::copy_file(filename_cstr, backup_cstr) != 0 {
                        error.set_translated(
                            Some(c"E509: Cannot create backup file (add ! to override)"),
                            None,
                        );
                        crate::allocation::xfree((*backup).cast());
                        *backup = ptr::null_mut();
                        continue;
                    }
                    let _ = crate::runtime_rs::uv::fs::chmod(backup_cstr, permissions & 0o777);
                    #[cfg(unix)]
                    {
                        // A nonexistent backup has no initialized pre-copy stat. Query the created
                        // file before reading its group, rather than reading native uninitialized data.
                        if !valid_new_info
                            && let Ok(info) = crate::runtime_rs::uv::fs::stat(backup_cstr)
                        {
                            new_info = info;
                            valid_new_info = true;
                        }
                        let old_gid = old_info.gid;
                        if (!valid_new_info || new_info.gid != old_gid)
                            && super::host::set_file_owner(backup_cstr, u64::MAX, old_gid) != 0
                        {
                            let _ = crate::runtime_rs::uv::fs::chmod(
                                backup_cstr,
                                (permissions & 0o707) | ((permissions & 0o7) << 3),
                            );
                        }
                        let _ = crate::runtime_rs::uv::fs::utime(
                            backup_cstr,
                            old_info.times[0][0] as f64,
                            old_info.times[1][0] as f64,
                        );
                    }
                    super::host::set_file_acl(*backup, acl);
                    if super::HAS_FILE_XATTR {
                        super::host::copy_file_xattr(filename_cstr, backup_cstr);
                    }
                    error.clear();
                    break;
                }
            }
            if (*backup).is_null() && !error.has_message() {
                error.set_translated(
                    Some(c"E509: Cannot create backup file (add ! to override)"),
                    None,
                );
            }
            if (allocation_error || error.has_message()) && !force {
                return 0;
            }
            error.clear();
        } else {
            if readonly
                && CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'W')
            {
                error.set_numbered("E504", super::host::write_readonly_message(true));
                return 0;
            }
            while *directories != 0 {
                *backup = buf_get_backup_name(
                    Some(filename_cstr),
                    Some(&mut directories),
                    false,
                    (!extension.is_null()).then(|| CStr::from_ptr(extension.cast())),
                );
                if !(*backup).is_null()
                    && *super::KEEP_BACKUP == 0
                    && crate::runtime_rs::uv::fs::stat(CStr::from_ptr((*backup).cast())).is_ok()
                {
                    let name_length = CStr::from_ptr((*backup).cast()).to_bytes().len();
                    let extension_length = CStr::from_ptr(extension.cast()).to_bytes().len();
                    let replace = (*backup).add(name_length.saturating_sub(1 + extension_length));
                    *replace = b'z';
                    while *replace > b'a'
                        && crate::runtime_rs::uv::fs::stat(CStr::from_ptr((*backup).cast())).is_ok()
                    {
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
fn restore_write_backup(
    backup: Option<&CStr>,
    copy: bool,
    destination_is_filename: bool,
    filename: &CStr,
    is_cow_temp: bool,
    new_file: bool,
    end: &mut i32,
) -> bool {
    if let Some(backup_cstr) = backup
        && (destination_is_filename || is_cow_temp)
    {
        if !copy || crate::runtime_rs::uv::fs::stat(filename).is_err() {
            // SAFETY: `backup_cstr` and `filename` are valid NUL-terminated path C strings.
            unsafe {
                eval_retired::vim_rename(
                    backup_cstr.as_ptr().cast_mut().cast(),
                    filename.as_ptr().cast_mut().cast(),
                );
            }
        }
        if copy && crate::runtime_rs::uv::fs::stat(filename).is_ok() {
            let _ = crate::runtime_rs::uv::fs::unlink(backup_cstr);
        }
    }
    if !new_file && crate::runtime_rs::uv::fs::stat(filename).is_err() {
        *end = 0;
    }
    !is_cow_temp && !destination_is_filename
}
fn write_message_append(text: &CStr) {
    // SAFETY: `IO_BUFFER` is a static 1025-byte scratch buffer on the main thread.
    unsafe {
        let length = CStr::from_ptr(super::IO_BUFFER.cast()).to_bytes().len();
        fileinfo_append(
            core::slice::from_raw_parts_mut(super::IO_BUFFER.add(length), 1025 - length),
            text.to_bytes(),
        );
    }
}
#[allow(clippy::too_many_arguments)]
fn buf_write(
    live_buf_arg: Option<reovim_base::typed_refs::LiveBufferMut<'_>>,
    filename_cstr: Option<&CStr>,
    short_name_cstr: Option<&CStr>,
    mut start: i32,
    mut end: i32,
    live_args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    append: bool,
    force: bool,
    reset_changed: bool,
    filtering: bool,
) -> i32 {
    use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveExarg, buf, exarg};
    let Some(live_buf_init_mut) = live_buf_arg else {
        return 0;
    };
    let mut buffer = live_buf_init_mut.as_ptr();
    let mut filename: *mut u8 =
        filename_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let mut short_name: *mut u8 =
        short_name_cstr.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let args = live_args.map_or(ptr::null_mut(), LiveExarg::as_ptr);
    // SAFETY: `live_buf_arg`, `filename_cstr`, `short_name_cstr`, and `live_args` are validated live inputs on the main thread.
    unsafe {
        let Some(live_buf_init) = LiveBuffer::from_raw(buffer) else {
            return 0;
        };
        let mut status = 1;
        let saved_scroll = reovim_base::editor_globals::msg_scroll();
        let mut previous_interrupt = *super::host::buffer_interrupt();
        let whole = start == 1 && end == live_buf_init.read(buf::LINES);
        let mut undo_file = false;
        let mut hash_context = crate::codec::sha256::Context {
            total: [0; 2],
            state: [0; 8],
            buffer: [0; 64],
        };
        let backup_options = super::host::write_get_backup_options(buffer);
        if filename.is_null() || *filename == 0 {
            return 0;
        }
        if live_buf_init.read(buf::MEMFILE).is_null() {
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
        let mut state = WriteBuffer::new(super::WRITE_BUFFER_SIZE as usize);
        reovim_base::editor_globals::set_ex_no_reprint(true);
        if live_buf_init.read(buf::FULL_NAME).is_null()
            && reset_changed
            && whole
            && buffer == *super::host::current_buf()
            && !bt_nofilename_live(live_buf_init)
            && !filtering
            && (!append
                || CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'P'))
            && CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                .to_bytes()
                .contains(&b'F')
        {
            if crate::upcalls_l2::reovim_upcall_l2_set_rw_fname(
                filename.cast_const().cast(),
                short_name.cast_const().cast(),
            ) == 0
            {
                return 0;
            }
            buffer = *super::host::current_buf();
        }
        let Some(mut live_buf) = LiveBufferMut::from_raw(buffer) else {
            return 0;
        };
        if short_name.is_null() {
            short_name = filename;
        }
        let mut full_name = filename;
        #[cfg(unix)]
        {
            filename = short_name;
        }
        let original_name = live_buf.read(buf::FULL_NAME);
        let overwriting = !original_name.is_null()
            && super::host::compare_filename(full_name, original_name) == 0;
        *super::host::no_wait_return() += 1;
        let original_start = live_buf.read(buf::OP_START);
        let original_end = live_buf.read(buf::OP_END);
        let mut start_position = original_start;
        start_position.line = start;
        start_position.col = 0;
        live_buf.write(buf::OP_START, start_position);
        let mut end_position = original_end;
        end_position.line = end;
        end_position.col = 0;
        live_buf.write(buf::OP_END, end_position);
        let short_name_cstr = (!short_name.is_null()).then(|| CStr::from_ptr(short_name.cast()));
        let event_status = buf_write_do_autocmds(
            live_buf.as_ref(),
            &mut filename,
            &mut short_name,
            &mut full_name,
            short_name_cstr,
            start,
            &mut end,
            LiveExarg::from_raw(args),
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
        if super::host::command_flags_val() & crate::value::window::LOCK_MARKS_FLAG != 0 {
            live_buf.write(buf::OP_START, original_start);
            live_buf.write(buf::OP_END, original_end);
        }
        reovim_base::editor_globals::set_msg_scroll(i32::from(
            !(super::host::write_shortmessage(super::SHORTMESS_OVERWRITE_FLAG) && !*super::EXITING),
        ));
        if !filtering {
            let msg_name = if cfg!(unix) { filename } else { short_name };
            eval_retired::reovim_write_busy_message(
                live_buf.as_ref(),
                CStr::from_ptr(msg_name.cast()),
            );
        }
        reovim_base::editor_globals::set_msg_scroll(0);
        let size = state.capacity();
        let mut error = WriteError::default();
        let mut permissions = 0;
        let (mut new_file, mut device, mut readonly) = (false, false, false);
        let (mut backup, mut free_encoding, mut acl) = (
            ptr::null_mut::<u8>(),
            ptr::null_mut::<u8>(),
            ptr::null_mut::<c_void>(),
        );
        // OS failures leave Stat partially untouched. Initialize storage, and snapshot any
        // existing destination before backup/ownership reads, including writes to a different file.
        let mut old_info = crate::filesystem::Stat::default();
        let mut backup_copy = false;
        let mut destination = ptr::null_mut();
        let success = 'operation: {
            let fname_cstr = (!filename.is_null()).then(|| CStr::from_ptr(filename.cast()));
            if get_fileinfo(
                LiveBuffer::from_raw(buffer),
                fname_cstr,
                overwriting,
                force,
                &mut old_info,
                &mut permissions,
                &mut device,
                &mut new_file,
                &mut readonly,
                &mut error,
            ) == 0
            {
                break 'operation false;
            }
            if !new_file {
                if !overwriting
                    && !device
                    && let Some(fname) = fname_cstr
                {
                    old_info = crate::runtime_rs::uv::fs::stat(fname).unwrap_or_default();
                }
                acl = super::host::write_get_acl(filename);
            }
            let mut do_backup = *super::WRITE_BACKUP_ENABLED != 0
                || *super::KEEP_BACKUP != 0
                || **super::WRITE_PATCH_MODE != 0;
            if do_backup
                && **super::WRITE_BACKUP_SKIP != 0
                && super::host::write_skip_file(
                    CStr::from_ptr((*super::WRITE_BACKUP_SKIP).cast()),
                    (!short_name.is_null()).then(|| CStr::from_ptr(short_name.cast())),
                    (!full_name.is_null()).then(|| CStr::from_ptr(full_name.cast())),
                )
            {
                do_backup = false;
            }
            previous_interrupt = *super::host::buffer_interrupt();
            *super::host::buffer_interrupt().cast_mut() = false;
            live_buf.write(buf::SAVING, true);
            if !(append && **super::WRITE_PATCH_MODE == 0)
                && !filtering
                && permissions >= 0
                && do_backup
                && buf_write_make_backup(
                    fname_cstr.unwrap_or(c""),
                    append,
                    &old_info,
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
                && old_info.uid == super::host::write_user_id()
                && !CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'W')
            {
                permissions |= 0o200;
                if let Some(fname) = fname_cstr {
                    let _ = crate::runtime_rs::uv::fs::chmod(fname, permissions);
                }
                made_writable = true;
            }
            if force
                && overwriting
                && !CStr::from_ptr((*super::host::buffer_cpoptions()).cast())
                    .to_bytes()
                    .contains(&b'Z')
            {
                live_buf.write(buf::READONLY, 0);
                reovim_base::editor_globals::set_need_maketitle(1);
                super::host::status_redraw_all();
            }
            end = end.min(live_buf.read(buf::LINES));
            if live_buf.read(buf::MLFLAGS) & crate::value::window::EMPTY_ML_FLAG != 0 {
                start = end + 1;
            }
            if reset_changed && !new_file && overwriting && !(*super::EXITING && !backup.is_null())
            {
                let fsync = live_buf.read(buf::FSYNC);
                super::host::write_preserve(
                    buffer,
                    if fsync >= 0 {
                        fsync
                    } else {
                        *super::WRITE_FSYNC_ENABLED
                    } != 0,
                );
                if *super::host::buffer_interrupt() {
                    error.set_translated(Some(super::host::write_error_text(0)), None);
                    if restore_write_backup(
                        (!backup.is_null()).then(|| CStr::from_ptr(backup.cast())),
                        backup_copy,
                        destination == filename,
                        CStr::from_ptr(filename.cast()),
                        false,
                        new_file,
                        &mut end,
                    ) {
                        crate::allocation::xfree(destination.cast());
                    }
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
            let encoding = if let Some(live_args) = LiveExarg::from_raw(args)
                && live_args.read(exarg::FORCE_ENCODING) != 0
            {
                let encoding = live_args
                    .read(exarg::COMMAND_NAME)
                    .add(live_args.read(exarg::FORCE_ENCODING) as usize);
                let canonical = crate::value::mbyte::reovim_enc_canonize(encoding);
                free_encoding = canonical;
                canonical
            } else {
                live_buf.read(buf::FILEENCODING)
            };
            let converted = eval_retired::reovim_write_need_conversion(encoding);
            let mut write_flags = 0;
            if converted {
                write_flags = eval_retired::get_fio_flags(encoding);
                if write_flags & (FIO_UCS2 | FIO_UCS4 | FIO_UTF16 | FIO_UTF8) != 0 {
                    let cap = size
                        * if write_flags & (FIO_UCS2 | FIO_UTF16 | FIO_UTF8) != 0 {
                            2
                        } else {
                            4
                        };
                    state.converted = vec![0u8; cap];
                }
            }
            if converted && write_flags == 0 {
                state.iconv = crate::value::mbyte::reovim_my_iconv_open(
                    encoding,
                    c"utf-8".as_ptr().cast_mut().cast(),
                );
                if state.iconv as usize != usize::MAX {
                    state.converted = vec![0u8; size * super::WRITE_ICONV_MULTIPLIER];
                    state.first = true;
                } else if **super::WRITE_CHARCONVERT != 0 {
                    destination = eval_retired::vim_tempname();
                    if destination.is_null() {
                        error.set_translated(Some(c"E214: Can't find temp file for writing"), None);
                        if restore_write_backup(
                            (!backup.is_null()).then(|| CStr::from_ptr(backup.cast())),
                            backup_copy,
                            destination == filename,
                            CStr::from_ptr(filename.cast()),
                            false,
                            new_file,
                            &mut end,
                        ) {
                            crate::allocation::xfree(destination.cast());
                        }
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
                    if restore_write_backup(
                        (!backup.is_null()).then(|| CStr::from_ptr(backup.cast())),
                        backup_copy,
                        destination == filename,
                        CStr::from_ptr(filename.cast()),
                        false,
                        new_file,
                        &mut end,
                    ) {
                        crate::allocation::xfree(destination.cast());
                    }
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
                        let dst_cstr = CStr::from_ptr(destination.cast());
                        if crate::runtime_rs::uv::fs::access(dst_cstr, 2).is_ok() {
                            let dst_bytes = dst_cstr.to_bytes();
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
                        let dst_cstr = CStr::from_ptr(destination.cast());
                        #[cfg(unix)]
                        {
                            descriptor = if let Some(fd) = cow_preopened_fd.take() {
                                fd
                            } else {
                                crate::runtime_rs::uv::error::UvError::status(
                                    crate::runtime_rs::uv::fs::open(dst_cstr, open_flags, mode),
                                )
                            };
                        }
                        #[cfg(not(unix))]
                        {
                            descriptor = crate::runtime_rs::uv::error::UvError::status(
                                crate::runtime_rs::uv::fs::open(dst_cstr, open_flags, mode),
                            );
                        }
                        if descriptor >= 0 {
                            break;
                        }
                        if !error.has_message() {
                            #[cfg(unix)]
                            {
                                if (!new_file && old_info.links > 1)
                                    || crate::runtime_rs::uv::fs::lstat(CStr::from_ptr(
                                        filename.cast(),
                                    ))
                                    .is_ok_and(|info| info.id() != old_info.id())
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
                                        && !CStr::from_ptr(
                                            (*super::host::buffer_cpoptions()).cast(),
                                        )
                                        .to_bytes()
                                        .contains(&b'W')
                                        && permissions >= 0
                                    {
                                        if permissions & 0o200 == 0 {
                                            made_writable = true;
                                        }
                                        permissions |= 0o200;
                                        if old_info.uid != super::host::write_user_id()
                                            || old_info.gid != super::host::write_group_id()
                                        {
                                            permissions &= 0o777;
                                        }
                                        if !append {
                                            let _ = crate::runtime_rs::uv::fs::unlink(dst_cstr);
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
                                        let _ = crate::runtime_rs::uv::fs::unlink(dst_cstr);
                                    }
                                    continue;
                                }
                            }
                        }
                        if restore_write_backup(
                            (!backup.is_null()).then(|| CStr::from_ptr(backup.cast())),
                            backup_copy,
                            destination == filename,
                            CStr::from_ptr(filename.cast()),
                            #[cfg(unix)]
                            cow_temp.is_some(),
                            #[cfg(not(unix))]
                            false,
                            new_file,
                            &mut end,
                        ) {
                            crate::allocation::xfree(destination.cast());
                        }
                        break 'operation false;
                    }
                    state.fd = descriptor;
                }
                error.clear();
                characters = 0i64;
                let forced_binary =
                    LiveExarg::from_raw(args).map_or(0, |a| a.read(exarg::FORCE_BINARY));
                let binary = if forced_binary != 0 {
                    i32::from(forced_binary == super::WRITE_FORCE_BINARY)
                } else {
                    live_buf.read(buf::BINARY)
                };
                if live_buf.read(buf::BOM) != 0 && binary == 0 && (!append || permissions < 0) {
                    let bom_flags = eval_retired::get_fio_flags(encoding);
                    state.len = make_bom_bytes(&mut state.buffer[..4], bom_flags);
                    if state.len > 0 {
                        state.flags = FIO_NOCONVERT | write_flags;
                        if buf_write_bytes(&mut state) == 0 {
                            end = 0;
                        } else {
                            characters = characters.wrapping_add(state.len as i64);
                        }
                    }
                }
                state.start_line = start;
                undo_file = live_buf.read(buf::UNDOFILE) != 0
                    && overwriting
                    && !append
                    && !filtering
                    && reset_changed
                    && !checking_conversion;
                if undo_file {
                    super::host::write_hash_start(&mut hash_context);
                }
                state.len = 0;
                state.flags = write_flags;
                file_format = super::host::write_file_format(buffer, args);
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
                            characters = characters.wrapping_add((remaining - state.len) as i64);
                            flush_ok = state.len == 0;
                        }
                    }
                    if !flush_ok {
                        end == 0
                    } else {
                        let omit_last_eol = (binary != 0 || live_buf.read(buf::FIXEOL) == 0)
                            && ((binary != 0 && end == live_buf.read(buf::NOEOL_LINE))
                                || (end == live_buf.read(buf::LINES)
                                    && live_buf.read(buf::EOL) == 0));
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
                        super::host::write_hash_update(&mut hash_context, input, rest.len() + 1);
                    }
                    while !rest.is_empty() {
                        WRITE_COPY_OPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let count = rest.len().min(size - state.len);
                        let chunk = &mut state.buffer[state.len..state.len + count];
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
                        state.len += count;
                        if state.len != size {
                            continue;
                        }
                        if buf_write_bytes(&mut state) == 0 {
                            end = 0;
                            break;
                        }
                        characters = characters.wrapping_add((size - state.len) as i64);
                        state.start_line = line;
                    }
                    if end == 0
                        || (line == end
                            && (binary != 0 || live_buf.read(buf::FIXEOL) == 0)
                            && ((binary != 0 && line == live_buf.read(buf::NOEOL_LINE))
                                || (line == live_buf.read(buf::LINES)
                                    && live_buf.read(buf::EOL) == 0)))
                    {
                        line += 1;
                        no_eol = true;
                        break;
                    }
                    if file_format == super::WRITE_EOL_UNIX {
                        state.push_byte(b'\n');
                    } else {
                        state.push_byte(b'\r');
                        if file_format == super::WRITE_EOL_DOS {
                            if state.len == size {
                                if buf_write_bytes(&mut state) == 0 {
                                    end = 0;
                                    break;
                                }
                                characters = characters.wrapping_add((size - state.len) as i64);
                            }
                            state.push_byte(b'\n');
                        }
                    }
                    if state.len == size {
                        if buf_write_bytes(&mut state) == 0 {
                            end = 0;
                            break;
                        }
                        characters = characters.wrapping_add((size - state.len) as i64);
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
                    characters = characters.wrapping_add((remaining - state.len) as i64);
                }
                if end != 0 && state.len > 0 {
                    state.conversion_error = 1;
                    state.error_line = end;
                    end = 0;
                }
                if live_buf.read(buf::FIXEOL) == 0 && live_buf.read(buf::EOF) != 0 {
                    super::host::write_bytes_native(state.fd, b"\x1a");
                }
                if !checking_conversion || end == 0 {
                    break;
                }
                checking_conversion = false;
            }
            if !checking_conversion {
                let fsync = live_buf.read(buf::FSYNC);
                if (if fsync >= 0 {
                    fsync
                } else {
                    *super::WRITE_FSYNC_ENABLED
                }) != 0
                {
                    let sync_error = super::host::write_fsync(descriptor);
                    if sync_error != 0 && sync_error != super::WRITE_SYNC_UNSUPPORTED && !device {
                        error.set_translated(
                            Some(super::host::write_error_text(1)),
                            Some(sync_error),
                        );
                        end = 0;
                    }
                }
                if !backup_copy && super::HAS_FILE_XATTR && !backup.is_null() {
                    super::host::copy_file_xattr(
                        CStr::from_ptr(backup.cast()),
                        CStr::from_ptr(destination.cast()),
                    );
                }
                #[cfg(unix)]
                if !backup.is_null() && !backup_copy {
                    let old_uid = old_info.uid;
                    let old_gid = old_info.gid;
                    let dst_cstr = CStr::from_ptr(destination.cast());
                    let owner_matches = crate::runtime_rs::uv::fs::stat(dst_cstr)
                        .is_ok_and(|info| info.uid == old_uid && info.gid == old_gid);
                    if !owner_matches {
                        super::host::set_descriptor_owner(descriptor, old_uid, old_gid);
                        if permissions >= 0 {
                            let _ = crate::runtime_rs::uv::fs::chmod(dst_cstr, permissions);
                        }
                    }
                    buf_set_file_id(LiveBufferMut::from_raw(buffer));
                } else if !live_buf.read(buf::FILE_ID_VALID) {
                    buf_set_file_id(LiveBufferMut::from_raw(buffer));
                }
                let close_error = crate::runtime_rs::uv::error::UvError::status(
                    crate::runtime_rs::uv::fs::close(descriptor),
                );
                if close_error != 0 {
                    error.set_translated(Some(c"E512: Close failed: %s"), Some(close_error));
                    end = 0;
                }
                #[cfg(unix)]
                if made_writable {
                    permissions &= !0o200;
                }
                if permissions >= 0 {
                    let _ = crate::runtime_rs::uv::fs::chmod(
                        CStr::from_ptr(destination.cast()),
                        permissions,
                    );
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
                                buf_set_file_id(reovim_base::typed_refs::LiveBufferMut::from_raw(
                                    buffer,
                                ));
                            } else {
                                end = 0;
                            }
                        }
                    }
                } else if destination != filename {
                    let dst_cstr = CStr::from_ptr(destination.cast());
                    if end != 0
                        && super::host::write_character_convert(
                            CStr::from_ptr(encoding.cast()),
                            dst_cstr,
                            CStr::from_ptr(filename.cast()),
                        ) == 0
                    {
                        state.conversion_error = 1;
                        end = 0;
                    }
                    let _ = crate::runtime_rs::uv::fs::unlink(dst_cstr);
                    crate::allocation::xfree(destination.cast());
                }
                #[cfg(not(unix))]
                if destination != filename {
                    let dst_cstr = CStr::from_ptr(destination.cast());
                    if end != 0
                        && super::host::write_character_convert(
                            CStr::from_ptr(encoding.cast()),
                            dst_cstr,
                            CStr::from_ptr(filename.cast()),
                        ) == 0
                    {
                        state.conversion_error = 1;
                        end = 0;
                    }
                    let _ = crate::runtime_rs::uv::fs::unlink(dst_cstr);
                    crate::allocation::xfree(destination.cast());
                }
            }
            if end == 0 {
                if !error.has_message() {
                    if state.conversion_error != 0 {
                        if state.error_line == 0 {
                            error.set_translated(Some(super::host::write_error_text(2)), None);
                        } else {
                            error.set_owned(super::host::write_conversion_error_line(
                                state.error_line,
                            ));
                        }
                    } else {
                        error.set_translated(
                            Some(super::host::write_error_text(
                                if *super::host::buffer_interrupt() {
                                    0
                                } else {
                                    3
                                },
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
                        if super::host::copy_file(
                            CStr::from_ptr(backup.cast()),
                            CStr::from_ptr(filename.cast()),
                        ) == 0
                        {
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
                eval_retired::reovim_write_quoted_name(
                    1025,
                    live_buf.as_ref(),
                    CStr::from_ptr(filename.cast()),
                );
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
                    let abbreviated =
                        super::host::write_shortmessage(super::SHORTMESS_ABBREVIATION_FLAG);
                    write_message_append(if append {
                        if abbreviated { c" [a]" } else { c" appended" }
                    } else if abbreviated {
                        c" [w]"
                    } else {
                        c" written"
                    });
                }
                let io_len = crate::garray::string_len(super::IO_BUFFER);
                let io_slice = core::slice::from_raw_parts_mut(super::IO_BUFFER, io_len + 1);
                let msg = super::host::write_message_success(io_slice);
                super::host::fileinfo_keep_message(msg);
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
                let tick = live_buf.as_ref().changedtick();
                if live_buf.read(buf::LAST_TICK).wrapping_add(1) == tick {
                    live_buf.write(buf::LAST_TICK, tick);
                }
                super::host::write_undo_unchanged(buffer);
                super::host::write_undo_save_number(buffer);
            }
            if overwriting {
                super::host::memline_timestamp(live_buf.as_ref());
                let flags = live_buf.read(buf::FLAGS);
                live_buf.write(
                    buf::FLAGS,
                    flags
                        & if append {
                            !crate::value::window::BUFFER_NEW_FLAG
                        } else {
                            !super::BUFFER_WRITE_MASK
                        },
                );
            }
            if **super::WRITE_PATCH_MODE != 0 && do_backup {
                let original = eval_retired::modname(filename, *super::WRITE_PATCH_MODE, false);
                if !backup.is_null() {
                    if original.is_null() {
                        super::host::write_patch_error(0);
                    } else if crate::runtime_rs::uv::fs::stat(CStr::from_ptr(original.cast()))
                        .is_err()
                    {
                        eval_retired::vim_rename(backup, original);
                        crate::allocation::xfree(backup.cast());
                        backup = ptr::null_mut();
                        #[cfg(unix)]
                        {
                            let _ = crate::runtime_rs::uv::fs::utime(
                                CStr::from_ptr(original.cast()),
                                old_info.times[0][0] as f64,
                                old_info.times[1][0] as f64,
                            );
                        }
                    }
                } else {
                    let empty_fd = if original.is_null() {
                        -1
                    } else {
                        crate::runtime_rs::uv::error::UvError::status(
                            crate::runtime_rs::uv::fs::open(
                                CStr::from_ptr(original.cast()),
                                super::WRITE_PATCH_OPEN_FLAGS,
                                if permissions < 0 {
                                    0o666
                                } else {
                                    permissions & 0o777
                                },
                            ),
                        )
                    };
                    if empty_fd < 0 {
                        super::host::write_patch_error(1);
                    } else {
                        let _ = crate::runtime_rs::uv::fs::close(empty_fd);
                    }
                }
                if !original.is_null() {
                    let orig_perm =
                        crate::runtime_rs::uv::fs::stat(CStr::from_ptr(filename.cast()))
                            .map_or_else(|e| e.0, |s| s.mode as i32);
                    let _ = crate::runtime_rs::uv::fs::chmod(
                        CStr::from_ptr(original.cast()),
                        orig_perm & 0o777,
                    );
                    crate::allocation::xfree(original.cast());
                }
            }
            if *super::KEEP_BACKUP == 0
                && !backup.is_null()
                && state.conversion_error == 0
                && crate::runtime_rs::uv::error::UvError::status(crate::runtime_rs::uv::fs::unlink(
                    CStr::from_ptr(backup.cast()),
                )) != 0
            {
                super::host::write_patch_error(2);
            }
            true
        };
        if !success {
            *super::host::no_wait_return() -= 1;
        }
        live_buf.write(buf::SAVING, false);
        crate::allocation::xfree(backup.cast());
        crate::allocation::xfree(free_encoding.cast());
        drop(state);
        super::host::write_free_acl(acl);
        if error.has_message() {
            let msg_name = if cfg!(unix) { filename } else { short_name };
            eval_retired::reovim_write_quoted_name(
                925,
                live_buf.as_ref(),
                CStr::from_ptr(msg_name.cast()),
            );
            emit_err(&error);
            status = 0;
            if end == 0 {
                super::host::write_damage_warning();
                if let Ok(info) = crate::runtime_rs::uv::fs::stat(CStr::from_ptr(filename.cast())) {
                    old_info = info;
                    let (sec, nsec) = old_info.modified_time();
                    live_buf.write(buf::MTIME, sec);
                    live_buf.write(buf::MTIME_NS, nsec);
                    live_buf.write(buf::ORIG_SIZE, old_info.size);
                    live_buf.write(buf::ORIG_MODE, old_info.mode as i32);
                    live_buf.write(buf::MTIME_READ, sec);
                    live_buf.write(buf::MTIME_READ_NS, nsec);
                }
            }
        }
        reovim_base::editor_globals::set_msg_scroll(saved_scroll);
        if status == 1 && undo_file {
            let mut hash = [0u8; 32];
            super::host::write_hash_finish(&mut hash_context, hash.as_mut_ptr());
            if let Some(live_buf) = LiveBuffer::from_raw(buffer) {
                super::host::write_undo(live_buf, &mut hash);
            }
        }
        if !super::host::write_should_abort(status) {
            if let Some(live_buf) = LiveBuffer::from_raw(buffer) {
                buf_write_do_post_autocmds(
                    live_buf,
                    (!filename.is_null()).then(|| CStr::from_ptr(filename.cast())),
                    LiveExarg::from_raw(args),
                    append,
                    filtering,
                    reset_changed,
                    whole,
                );
            }
            if super::host::script_aborting() {
                status = 0;
            }
        }
        *super::host::buffer_interrupt().cast_mut() |= previous_interrupt;
        status
    }
}
export!(
    entry_custom "buf_write",
    buf_write_entry,
    (
        buffer: *mut c_void,
        filename: *mut u8,
        short_name: *mut u8,
        start: i32,
        end: i32,
        args: *mut c_void,
        append: bool,
        force: bool,
        reset_changed: bool,
        filtering: bool
    ) -> i32,
    {
        // SAFETY: Caller passes a live writable `buf_T*`, optional NUL-terminated paths, and optional `exarg_T*` on the main thread.
        let (live_buf, fname, sname, live_args) = unsafe {
            (
                reovim_base::typed_refs::LiveBufferMut::from_raw(buffer),
                (!filename.is_null()).then(|| CStr::from_ptr(filename.cast())),
                (!short_name.is_null()).then(|| CStr::from_ptr(short_name.cast())),
                reovim_base::typed_refs::LiveExarg::from_raw(args),
            )
        };
        buf_write(
            live_buf,
            fname,
            sname,
            start,
            end,
            live_args,
            append,
            force,
            reset_changed,
            filtering,
        )
    }
);
pub use buf_write_entry as reovim_buf_write;

#[cfg(test)]
mod write_layout_tests {
    use super::{ConvertedSlice, WriteBuffer, WriteError, buf_write_convert_builtin};

    #[test]
    fn write_buffer_push_convert_and_shift_remaining() {
        let mut wb = WriteBuffer::new(16);
        assert_eq!(wb.capacity(), 16);
        assert_eq!(wb.len, 0);

        // Push UTF-8 "é" (0xC3, 0xA9) + leading byte of incomplete 2-byte sequence (0xC3)
        for &b in &[0xc3u8, 0xa9, 0xc3] {
            wb.push_byte(b);
        }
        wb.flags = super::FIO_LATIN1;
        let (consumed, out) = buf_write_convert_builtin(&mut wb);
        assert_eq!(consumed, 2);
        match out {
            ConvertedSlice::Buffer(n) => {
                assert_eq!(n, 1);
                assert_eq!(wb.buffer[0], 0xe9);
            }
            ConvertedSlice::Converted(_) => panic!("latin1 converts in-place"),
        }
        // Shift trailing incomplete byte to front of buffer.
        let remaining = wb.len - consumed;
        wb.shift_remaining(consumed, remaining);
        assert_eq!(wb.len, 1);
        assert_eq!(wb.buffer[0], 0xc3);

        // Wide conversion (UTF-16LE) writes into owned `converted` Vec.
        let mut wide = WriteBuffer::new(8);
        wide.converted = vec![0u8; 16];
        wide.flags = super::FIO_UTF16 | super::FIO_ENDIAN_L;
        for &b in b"AB" {
            wide.push_byte(b);
        }
        let (consumed, out) = buf_write_convert_builtin(&mut wide);
        assert_eq!(consumed, 2);
        match out {
            ConvertedSlice::Converted(n) => {
                assert_eq!(n, 4);
                assert_eq!(&wide.converted[..4], &[b'A', 0, b'B', 0]);
            }
            ConvertedSlice::Buffer(_) => panic!("utf16 converts into converted vec"),
        }
    }

    #[test]
    fn write_error_owned_numbered_and_clear_lifecycle() {
        let mut err = WriteError::default();
        assert!(!err.has_message());

        err.set_numbered("E502", "is a directory");
        assert!(err.has_message());
        assert_eq!(err.number, Some("E502"));
        assert_eq!(err.message.as_deref(), Some("is a directory"));
        assert_eq!(err.argument, 0);

        err.set_owned(super::super::host::write_conversion_error_line(42));
        assert!(err.has_message());
        assert_eq!(err.number, None);
        assert!(
            err.message
                .as_deref()
                .unwrap()
                .contains("conversion failed in line 42")
        );

        err.clear();
        assert!(!err.has_message());
        assert_eq!(err.number, None);
        assert_eq!(err.argument, 0);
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
        assert_eq!(&latin[..written], &[b'a', 0xe9, b'\n', 0xbf]);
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
