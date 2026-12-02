//! Link-time upcall targets exported for L2 `reovim-storage` (`R1b`).

use core::ffi::c_void;
use core::mem;

/// # Safety
/// Forwards `read_eintr` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_read_eintr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_read_eintr(
    fd: i32,
    buf: *mut c_void,
    size: usize,
) -> isize {
    // SAFETY: caller upholds `read_eintr` file-descriptor and buffer contract.
    unsafe { crate::fileio::retired::c_read_eintr(fd, buf, size) }
}

/// # Safety
/// Forwards `write_eintr` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_write_eintr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_write_eintr(
    fd: i32,
    buf: *mut c_void,
    size: usize,
) -> isize {
    // SAFETY: caller upholds `write_eintr` file-descriptor and buffer contract.
    unsafe { crate::fileio::retired::c_write_eintr(fd, buf.cast_const(), size) }
}

/// # Safety
/// Forwards `os_fsync` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_os_fsync")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_os_fsync(fd: i32) -> i32 {
    // SAFETY: caller supplies an open file descriptor.
    unsafe { crate::filesystem::operations::os_fsync(fd) }
}

/// # Safety
/// Forwards `os_remove` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_os_remove")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_os_remove(path: *const u8) -> i32 {
    // SAFETY: caller guarantees NUL-terminated path.
    unsafe { crate::filesystem::operations::reovim_os_remove(path) }
}

/// # Safety
/// Returns filesystem block size for open descriptor `fd`.
#[unsafe(export_name = "reovim_upcall_l2_mf_block_size")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_block_size(fd: i32) -> u64 {
    // SAFETY: `info` is written by `reovim_os_fileinfo_fd` before reading blocksize.
    unsafe {
        let mut info = mem::MaybeUninit::<crate::filesystem::Stat>::uninit();
        if crate::filesystem::reovim_os_fileinfo_fd(fd, info.as_mut_ptr()) {
            crate::filesystem::reovim_os_fileinfo_blocksize(info.as_ptr())
        } else {
            0
        }
    }
}

/// # Safety
/// Checks if `name` exists (including symlinks) via `os_fileinfo_link`.
#[unsafe(export_name = "reovim_upcall_l2_mf_link_exists")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_link_exists(name: *const u8) -> bool {
    // SAFETY: caller guarantees NUL-terminated `name`.
    unsafe {
        let mut info = mem::MaybeUninit::<crate::filesystem::Stat>::uninit();
        crate::filesystem::reovim_os_fileinfo_link(name, info.as_mut_ptr())
    }
}

/// # Safety
/// Sets `FD_CLOEXEC` on open descriptor `fd`.
#[unsafe(export_name = "reovim_upcall_l2_mf_cloexec")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_cloexec(fd: i32) {
    // SAFETY: caller supplies an open file descriptor.
    unsafe {
        crate::filesystem::descriptors::os_set_cloexec(fd);
    }
}

/// # Safety
/// Forwards `os_breakcheck` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_os_breakcheck")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_os_breakcheck() {
    // SAFETY: forwards to `input::os::retired::os_breakcheck`.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck() }
}

/// # Safety
/// Forwards `os_char_avail` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_os_char_avail")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_os_char_avail() -> bool {
    // SAFETY: forwards to `input::os::retired::os_char_avail`.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_char_avail() }
}

/// # Safety
/// Forwards `FullName_save` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_full_name_save")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_full_name_save(
    fname: *const u8,
    force: bool,
) -> *mut u8 {
    // SAFETY: caller guarantees NUL-terminated `fname`.
    unsafe { crate::paths::retired::entry_full_name_save(fname, force) }
}

/// # Safety
/// Forwards `ml_get_buf` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_ml_get_buf")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_ml_get_buf(
    buf: *mut c_void,
    lnum: i32,
) -> *mut u8 {
    // SAFETY: caller guarantees valid `buf_T` pointer and line number.
    unsafe { crate::storage::memline::native::ml_get_buf(buf, lnum) }
}

/// # Safety
/// Forwards `ml_open_file` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_ml_open_file")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_ml_open_file(buf: *mut c_void) {
    // SAFETY: caller guarantees valid `buf_T` pointer.
    unsafe { crate::storage::memline::native::ml_open_file(buf) }
}

/// # Safety
/// Emits memfile error messages matching the retired `memfile.c` diagnostics.
#[unsafe(export_name = "reovim_upcall_l2_mf_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_error(kind: i32) {
    // SAFETY: all message literals are static NUL-terminated C strings.
    unsafe {
        let perror = |text: &core::ffi::CStr| {
            let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
            crate::message::semsg_fmt(
                c"%s: %s".as_ptr().cast(),
                &[
                    crate::message::FormatArg::Str(text.as_ptr().cast()),
                    crate::message::FormatArg::Str(crate::ffi::libc_ext::strerror(code)),
                ],
            );
        };
        match kind {
            0 => {
                crate::message::emsg(c"E72: Close error on swap file".as_ptr().cast());
            }
            1 => crate::message::reovim_iemsg(
                c"E293: Block was not locked".as_ptr().cast(),
                &raw const crate::decoration_provider::reovim_message_core_host,
            ),
            2 => perror(c"E294: Seek error in swap file read"),
            3 => perror(c"E295: Read error in swap file"),
            4 => perror(c"E296: Seek error in swap file write"),
            5 => {
                crate::message::emsg(c"E297: Write error in swap file".as_ptr().cast());
            }
            6 => {
                crate::message::emsg(
                    c"E300: Swap file already exists (symlink attack?)"
                        .as_ptr()
                        .cast(),
                );
            }
            _ => {}
        }
    }
}

/// # Safety
/// `buffer` must be a valid buffer pointer and `count`/`flags` non-null writable pointers.
#[unsafe(export_name = "reovim_upcall_l2_diff_ml_lines_info")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_diff_ml_lines_info(
    buffer: *mut c_void,
    count: *mut i32,
    flags: *mut i32,
) {
    // SAFETY: reads `memline::Lines` at `LINES_OFFSET` from the valid buffer pointer.
    unsafe {
        let lines = crate::options::field::<crate::storage::memline::Lines>(
            buffer,
            crate::storage::memline::LINES_OFFSET,
        );
        *count = (*lines).count;
        *flags = (*lines).flags;
    }
}

/// # Safety
/// Forwards `memline::reovim_ml_get_length` for `reovim-storage::diff_engine`.
#[unsafe(export_name = "reovim_upcall_l2_diff_ml_get_length")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_diff_ml_get_length(
    buffer: *mut c_void,
    lnum: i32,
) -> i32 {
    // SAFETY: forwards to `reovim_ml_get_length` with the active memline host.
    unsafe {
        crate::storage::memline::reovim_ml_get_length(
            buffer,
            lnum,
            &crate::storage::memline::native::REOVIM_MEMLINE_HOST.0,
        )
    }
}

/// # Safety
/// `read_host` must point to a valid `crate::fileio::read_support::ReadHost`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_default_fileformat")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_default_fileformat(
    read_host: *const c_void,
) -> i32 {
    // SAFETY: caller guarantees `read_host` points to a live `ReadHost`.
    unsafe {
        let h = &*read_host.cast::<crate::fileio::read_support::ReadHost>();
        crate::options::reovim_default_fileformat((*h.messages()).options())
    }
}

/// # Safety
/// `read_host` must point to a valid `crate::fileio::read_support::ReadHost`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_set_fileformat")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_set_fileformat(
    format: i32,
    flags: i32,
    read_host: *const c_void,
) {
    // SAFETY: caller guarantees `read_host` points to a live `ReadHost`.
    unsafe {
        let h = &*read_host.cast::<crate::fileio::read_support::ReadHost>();
        crate::options::reovim_set_fileformat(format, flags, (*h.messages()).options());
    }
}

/// # Safety
/// `read_host` must point to a valid `crate::fileio::read_support::ReadHost` and `line` to a valid line buffer.
#[unsafe(export_name = "reovim_upcall_l2_fileio_ml_append_current")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_ml_append_current(
    lnum: i32,
    line: *mut u8,
    len: i32,
    newfile: i32,
    read_host: *const c_void,
) -> i32 {
    // SAFETY: caller guarantees `read_host` points to a live `ReadHost`.
    unsafe {
        let h = &*read_host.cast::<crate::fileio::read_support::ReadHost>();
        crate::storage::memline::reovim_ml_append_current(lnum, line, len, newfile, h.lines())
    }
}

/// # Safety
/// `read_host` must point to a live `ReadHost` and all output pointers must be non-null writable.
#[unsafe(export_name = "reovim_upcall_l2_fileio_iconv_step")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_iconv_step(
    read_host: *const c_void,
    fd: *mut c_void,
    input: *mut *const u8,
    left: *mut usize,
    output: *mut *mut u8,
    room: *mut usize,
    incomplete: *mut bool,
) -> usize {
    // SAFETY: forwards to `mbyte.iconv` and reads the iconv errno slot.
    unsafe {
        let h = &*read_host.cast::<crate::fileio::read_support::ReadHost>();
        let mbyte = &*(*h.messages()).mbyte();
        let result = mbyte.iconv(fd, input, left, output, room);
        *incomplete = result == usize::MAX && mbyte.get_errno() == *mbyte.errnos().add(1);
        result
    }
}

/// # Safety
/// `read_host` must point to a live `ReadHost` and `base <= p` in a valid UTF-8 buffer.
#[unsafe(export_name = "reovim_upcall_l2_fileio_utf_head_off")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_utf_head_off(
    read_host: *const c_void,
    base: *const u8,
    p: *const u8,
) -> i32 {
    // SAFETY: forwards to `reovim_utf_head_off` using the active `MbyteHost`.
    unsafe {
        let h = &*read_host.cast::<crate::fileio::read_support::ReadHost>();
        let mbyte = &*(*h.messages()).mbyte();
        crate::value::mbyte::reovim_utf_head_off(base, p, mbyte)
    }
}

/// # Safety
/// `read_host` must point to a live `ReadHost` and `line_count`/`is_binary` must be non-null writable.
#[unsafe(export_name = "reovim_upcall_l2_fileio_decode_context")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_decode_context(
    read_host: *const c_void,
    line_count: *mut i32,
    is_binary: *mut bool,
) {
    // SAFETY: reads `Lines.count` and `BUFFER_BINARY` from the active buffer.
    unsafe {
        let h = &*read_host.cast::<crate::fileio::read_support::ReadHost>();
        let buffer = *h.windows().current_buf();
        *line_count = (*crate::options::field::<crate::storage::memline::Lines>(
            buffer,
            crate::storage::memline::LINES_OFFSET,
        ))
        .count;
        *is_binary = crate::options::load::<i32>(buffer, crate::value::window::BUFFER_BINARY) != 0;
    }
}

/// # Safety
/// Forwards `filesystem::operations::os_file_mkdir` for `reovim-storage::filesystem_buffered`.
#[unsafe(export_name = "reovim_upcall_l2_fs_os_file_mkdir")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_os_file_mkdir(path: *mut u8, mode: i32) -> i32 {
    // SAFETY: caller guarantees NUL-terminated `path`.
    unsafe { crate::filesystem::operations::os_file_mkdir(path, mode) }
}

/// # Safety
/// Reads the global `stdin_fd` value for `reovim-storage::filesystem_{buffered,descriptors}`.
#[unsafe(export_name = "reovim_upcall_l2_fs_stdin_fd")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_stdin_fd() -> i32 {
    // SAFETY: `stdin_fd` is a static global `i32`.
    unsafe { *(&raw const crate::startup::globals_retired::stdin_fd).cast::<i32>() }
}

/// # Safety
/// Forwards `uv::fs::open` for `reovim-storage::filesystem_descriptors`.
#[unsafe(export_name = "reovim_upcall_l2_fs_uv_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_uv_open(
    path: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    // SAFETY: caller guarantees non-null NUL-terminated `path`.
    unsafe {
        crate::runtime_rs::uv::error::UvError::status(crate::runtime_rs::uv::fs::open(
            core::ffi::CStr::from_ptr(path.cast()),
            flags,
            mode,
        ))
    }
}

/// # Safety
/// Forwards `uv::fs::close` for `reovim-storage::filesystem_descriptors`.
#[unsafe(export_name = "reovim_upcall_l2_fs_uv_close")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_uv_close(fd: i32) -> i32 {
    crate::runtime_rs::uv::error::UvError::status(crate::runtime_rs::uv::fs::close(fd))
}

/// # Safety
/// Forwards `UvError::from_sys_error` for `reovim-storage::filesystem_descriptors`.
#[unsafe(export_name = "reovim_upcall_l2_fs_uv_from_sys_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_uv_from_sys_error(error: i32) -> i32 {
    crate::runtime_rs::uv::error::UvError::from_sys_error(error).0
}

/// # Safety
/// Logs a `os_set_cloexec` failure for `reovim-storage::filesystem_descriptors`.
#[cfg(unix)]
#[unsafe(export_name = "reovim_upcall_l2_fs_log_cloexec_err")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_log_cloexec_err(
    level: i32,
    prefix: *const u8,
    prefix_len: usize,
    fd: i32,
    saved_errno: i32,
    line: u32,
) {
    // SAFETY: caller passes a valid UTF-8 slice `(prefix, prefix_len)` and valid errno.
    unsafe {
        let prefix_str =
            core::str::from_utf8_unchecked(core::slice::from_raw_parts(prefix, prefix_len));
        crate::logging::log_fmt(
            level,
            core::ptr::null(),
            c"os_set_cloexec",
            line,
            true,
            format_args!(
                "{prefix_str} {fd}: {}",
                crate::logging::cstr_lossy(crate::ffi::libc_ext::strerror(saved_errno)),
            ),
        );
    }
}

/// # Safety
/// Forwards `os_win_console::reovim_os_replace_stdin_to_conin` on Windows.
#[cfg(windows)]
#[unsafe(export_name = "reovim_upcall_l2_fs_replace_stdin_to_conin")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_replace_stdin_to_conin() {
    // SAFETY: called during stdin duplication on Windows.
    unsafe { crate::os_win_console::reovim_os_replace_stdin_to_conin() }
}

/// Returns mutable pointer to global `curbuf` for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_curbuf_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_curbuf_ptr() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curbuf).cast()
}

/// Returns pointer to `inhibit_delete_count` for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_inhibit_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_inhibit_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::inhibit_delete_count).cast()
}

/// Reports a memline internal error for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_error(kind: i32, b: *mut c_void, arg: i64) {
    // SAFETY: Caller passes valid buffer pointer and error kind/arg.
    unsafe { crate::storage::memline::native::ml_error(kind, b, arg) }
}

/// Opens a memline buffer on demand for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_open_buffer")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_open_buffer() -> i32 {
    // SAFETY: Delegates to `memline::native::ml_open_buffer`.
    unsafe { crate::storage::memline::native::ml_open_buffer() }
}

/// Reads the buffer fileformat (`EOL_*`) for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_get_fileformat")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_get_fileformat(buf: *mut c_void) -> i32 {
    // SAFETY: Caller passes a valid buffer pointer.
    unsafe { crate::options::option_retired::c_get_fileformat(buf) }
}

/// Computes UTF-8 head byte offset for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_utf_head_off")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_utf_head_off(
    base: *const u8,
    p: *const u8,
) -> i32 {
    // SAFETY: Caller passes valid pointers within the same line buffer.
    unsafe {
        crate::value::mbyte::reovim_utf_head_off(
            base,
            p,
            &raw const crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// Computes grapheme cluster byte length for `reovim-storage::memline`.
#[unsafe(export_name = "reovim_upcall_l2_ml_utfc_ptr2len")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_ml_utfc_ptr2len(text: *const u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 pointer.
    unsafe {
        crate::grapheme::reovim_utfc_ptr2len(text, crate::value::mbyte::retired::utf_composinglike)
    }
}

/// Returns global `'encoding'` pointer for `reovim-storage::fileio_encoding`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_p_enc")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_p_enc() -> *mut u8 {
    // SAFETY: `p_enc` is a process-global option string pointer.
    unsafe { *(&raw const crate::startup::globals_retired::p_enc).cast::<*mut u8>() }
}

/// Returns global `'charconvert'` pointer for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_p_ccv")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_p_ccv() -> *mut u8 {
    // SAFETY: `p_ccv` is a process-global option string pointer.
    unsafe { crate::fileio::retired::p_ccv() }
}

/// Returns global `'fileencodings'` pointer for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_p_fencs")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_p_fencs() -> *mut u8 {
    // SAFETY: `p_fencs` is a process-global option string pointer.
    unsafe { crate::fileio::retired::p_fencs() }
}

/// Returns global `'fileformats'` pointer for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_p_ffs")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_p_ffs() -> *mut u8 {
    // SAFETY: `p_ffs` is a process-global option string pointer.
    unsafe { *crate::options::retired::REOVIM_OPTION_HOST.0.fileformats() }
}

/// Returns mutable pointer to `got_int` for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_got_int_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_got_int_ptr() -> *mut bool {
    (&raw mut crate::startup::globals_retired::got_int).cast()
}

/// Returns canonical encoding properties for `reovim-storage::fileio_encoding`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_enc_canon_props")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_enc_canon_props(name: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated encoding name.
    unsafe {
        crate::value::mbyte::reovim_enc_canon_props(
            name,
            &crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// Canonicalizes an encoding name for `reovim-storage::fileio_encoding` / `fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_enc_canonize")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_enc_canonize(name: *const u8) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated encoding name.
    unsafe {
        crate::value::mbyte::reovim_enc_canonize(
            name.cast_mut(),
            &crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// Opens an iconv descriptor for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_my_iconv_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_my_iconv_open(
    to: *const u8,
    from: *const u8,
) -> *mut c_void {
    // SAFETY: Caller passes valid NUL-terminated encoding names.
    unsafe {
        crate::value::mbyte::reovim_my_iconv_open(
            to.cast_mut(),
            from.cast_mut(),
            &crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// Reads forced fileformat from buffer + `Exarg` for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_get_fileformat_force")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_get_fileformat_force(
    buf: *mut c_void,
    eap: *mut c_void,
) -> i32 {
    // SAFETY: Caller passes valid buffer and Exarg pointers.
    unsafe {
        crate::options::reovim_get_fileformat_force(
            buf,
            eap,
            &crate::options::retired::REOVIM_OPTION_HOST.0,
        )
    }
}

/// Sets `'fileformat'` option for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_set_ff")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_set_ff(t: i32, flags: i32) {
    // SAFETY: `REOVIM_OPTION_HOST` is a static immutable host descriptor.
    unsafe {
        crate::options::reovim_set_fileformat(
            t,
            flags,
            &crate::options::retired::REOVIM_OPTION_HOST.0,
        );
    }
}

/// Removes a file path for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_os_remove")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_os_remove(name: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path.
    unsafe { crate::filesystem::operations::reovim_os_remove(name) }
}

/// Checks whether a filename has an undofile for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_has_undofile")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_has_undofile(name: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated buffer filename.
    unsafe { crate::storage::undo::metadata::has_undofile(name.cast_mut()) }
}

/// Reports a fileio error via `emsg` for `reovim-storage`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_emsg")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_emsg(msg: *const u8) {
    // SAFETY: Caller passes valid NUL-terminated error message.
    unsafe {
        crate::message::emsg(msg);
    }
}

/// Closes an iconv descriptor for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_iconv_close")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_iconv_close(cd: *mut c_void) {
    // SAFETY: Caller passes a valid iconv descriptor.
    unsafe {
        crate::value::mbyte::retired::reovim_mbyte_host.iconv_close(cd);
    }
}

/// Returns opaque pointer to `ReadHost` for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_read_host_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_read_host_ptr() -> *const c_void {
    (crate::fileio::retired::read_host() as *const crate::fileio::read_support::ReadHost).cast()
}

/// Runs `'charconvert'` conversion for `reovim-storage::fileio_read_stream`.
#[unsafe(export_name = "reovim_upcall_l2_fileio_convert")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_convert(
    name: *mut u8,
    enc: *mut u8,
    fd: *mut i32,
) -> *mut u8 {
    // SAFETY: Caller passes valid file name, encoding name, and fd pointer.
    unsafe { crate::fileio::retired::read_host().convert(name, enc, fd) }
}

/// Extracts `bad_char`, `force_ff`, and forced encoding pointer from an `Exarg` pointer.
#[unsafe(export_name = "reovim_upcall_l2_fileio_exarg_info")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fileio_exarg_info(
    cmd: *mut c_void,
    bad_char: *mut i32,
    force_ff: *mut i32,
    force_enc_ptr: *mut *mut u8,
) {
    // SAFETY: Caller passes valid out pointers and nullable `Exarg` pointer.
    unsafe {
        if cmd.is_null() {
            *bad_char = 0;
            *force_ff = 0;
            *force_enc_ptr = core::ptr::null_mut();
        } else {
            let e = cmd.cast::<crate::value::abi_types::Exarg>();
            *bad_char = (*e).bad_char;
            *force_ff = (*e).force_ff;
            *force_enc_ptr = if (*e).force_enc != 0 {
                (*e).cmd.add((*e).force_enc as usize)
            } else {
                core::ptr::null_mut()
            };
        }
    }
}

/// Returns path tail pointer for `reovim-storage::fileio_patterns`.
#[unsafe(export_name = "reovim_upcall_l2_pat_tail")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_pat_tail(p: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated path pointer.
    unsafe { crate::paths::retired::reovim_native_path_host.tail(p) }
}

/// Splits an option part for `reovim-storage::fileio_patterns`.
#[unsafe(export_name = "reovim_upcall_l2_pat_copy_option_part")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_pat_copy_option_part(
    option: *mut *mut u8,
    buf: *mut u8,
    maxlen: usize,
    sep_chars: *mut u8,
) -> usize {
    // SAFETY: Caller passes valid option cursor, scratch buffer, and separator string.
    unsafe {
        crate::options::reovim_copy_option_part(
            option,
            buf,
            maxlen,
            sep_chars,
            &raw const crate::options::retired::REOVIM_OPTION_HOST.0,
        )
    }
}

/// Compiles a file pattern regex for `reovim-storage::fileio_patterns`.
#[unsafe(export_name = "reovim_upcall_l2_pat_regcomp")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_pat_regcomp(
    pat: *mut u8,
    magic: i32,
) -> *mut c_void {
    // SAFETY: Caller passes valid NUL-terminated regex pattern.
    unsafe { crate::upcalls_l3::reovim_upcall_l3_vim_regcomp(pat, magic).cast() }
}

/// Executes a compiled file pattern regex respecting `'fileignorecase'`.
#[unsafe(export_name = "reovim_upcall_l2_pat_regexec_file")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_pat_regexec_file(
    prog: *mut c_void,
    line: *mut u8,
) -> bool {
    // SAFETY: Caller passes valid compiled `Prog` and NUL-terminated subject string.
    unsafe {
        let options = &crate::options::retired::REOVIM_OPTION_HOST.0;
        let mut m: crate::value::abi_types::Match = core::mem::zeroed();
        m.ic = *options.file_ignore_case() != 0;
        m.prog = prog.cast();
        crate::upcalls_l3::reovim_upcall_l3_vim_regexec_string(&mut m, line, 0, false)
    }
}

/// Frees a compiled file pattern regex for `reovim-storage::fileio_patterns`.
#[unsafe(export_name = "reovim_upcall_l2_pat_regfree")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_pat_regfree(prog: *mut c_void) {
    // SAFETY: Caller passes a compiled `Prog` allocated by `reovim_upcall_l2_pat_regcomp`.
    unsafe {
        crate::options::retired::REOVIM_OPTION_HOST
            .0
            .completion_free_regex(prog.cast());
    }
}

/// Checks if `name` is executable for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_can_exe")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_can_exe(
    name: *const u8,
    path: *mut *mut u8,
    force: bool,
) -> bool {
    // SAFETY: Caller passes valid path pointers.
    unsafe { crate::filesystem::executable::reovim_os_can_exe(name, path, force) }
}

/// Returns current working directory for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_dirname")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_dirname(buf: *mut u8, len: usize) -> i32 {
    // SAFETY: Caller passes valid writable buffer of `len` bytes.
    unsafe { crate::filesystem::operations::reovim_os_dirname(buf, len) }
}

/// Resolves realpath for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_realpath")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_realpath(
    name: *const u8,
    buf: *mut u8,
    len: usize,
) -> *mut u8 {
    // SAFETY: Caller passes valid path and output buffer.
    unsafe { crate::filesystem::operations::reovim_os_realpath(name, buf, len) }
}

/// Checks if path is a directory for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_isdir")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_isdir(name: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated path.
    unsafe { crate::filesystem::reovim_os_isdir(name) }
}

/// Checks if path exists for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_path_exists")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_path_exists(name: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated path.
    unsafe { crate::filesystem::reovim_os_path_exists(name) }
}

/// Checks if file is readable for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_file_is_readable")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_file_is_readable(name: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated path.
    unsafe { crate::filesystem::reovim_os_file_is_readable(name) }
}

/// Queries OS file ID for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_fileid")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_fileid(
    path: *const u8,
    id: *mut c_void,
) -> bool {
    // SAFETY: Caller passes valid path and `FileId` out pointer.
    unsafe { crate::filesystem::reovim_os_fileid(path, id.cast()) }
}

/// Opens a directory scan for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_scandir")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_scandir(
    dir: *mut c_void,
    path: *const u8,
) -> bool {
    // SAFETY: Caller passes valid `DirectoryStorage` and path pointer.
    unsafe { crate::filesystem::operations::reovim_os_scandir(dir.cast(), path) }
}

/// Advances a directory scan for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_scandir_next")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_scandir_next(
    dir: *mut c_void,
) -> *const u8 {
    // SAFETY: Caller passes valid open `DirectoryStorage` pointer.
    unsafe { crate::filesystem::operations::os_scandir_next(dir.cast()) }
}

/// Closes a directory scan for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_os_closedir")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_os_closedir(dir: *mut c_void) {
    // SAFETY: Caller passes valid open `DirectoryStorage` pointer.
    unsafe { crate::filesystem::operations::reovim_os_closedir(dir.cast()) }
}

/// Checks if symlink/file exists without following links for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_link_exists")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_link_exists(name: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated path.
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        crate::filesystem::reovim_os_fileinfo_link(name, &mut info)
    }
}

/// Queries link `FileId` without following links for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_link_id")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_link_id(
    name: *const u8,
    id: *mut c_void,
) -> bool {
    // SAFETY: Caller passes valid path and `FileId` out pointer.
    unsafe {
        let mut info = crate::filesystem::Stat::default();
        if !crate::filesystem::reovim_os_fileinfo_link(name, &mut info) {
            return false;
        }
        id.cast::<crate::filesystem::FileId>().write(info.id());
        true
    }
}

/// Expands environment variables into `dst` for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_expand_env")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_expand_env(
    src: *mut u8,
    dst: *mut u8,
    dstlen: i32,
) -> usize {
    // SAFETY: Caller passes valid source and destination buffers.
    unsafe { crate::environment::expand::reovim_expand_env(src.cast_const().cast(), dst, dstlen) }
}

/// Expands environment variables allocating a copy for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_expand_env_save_opt")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_expand_env_save_opt(
    source: *mut u8,
    one: bool,
) -> *mut u8 {
    // SAFETY: Caller passes valid NUL-terminated source string.
    unsafe { crate::environment::expand::expand_env_save_opt_c(source.cast_const().cast(), one) }
}

/// Runs shell command and captures output for `reovim-storage::paths::wildcard`.
/// Returns pointer to the `var` field of a path option (`0=fic, 1=wig, 2=su, 3=path, 4=cdpath`).
#[unsafe(export_name = "reovim_upcall_l2_path_option_var")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_option_var(which: i32) -> *const c_void {
    use crate::options::ids::{
        K_OPT_CDPATH, K_OPT_FILEIGNORECASE, K_OPT_PATH, K_OPT_SUFFIXES, K_OPT_WILDIGNORE,
    };
    let opt_idx = match which {
        0 => K_OPT_FILEIGNORECASE,
        1 => K_OPT_WILDIGNORE,
        2 => K_OPT_SUFFIXES,
        3 => K_OPT_PATH,
        _ => K_OPT_CDPATH,
    };
    // SAFETY: `opt_idx` is a verified option constant.
    unsafe {
        let opt = crate::options::retired::get_option(opt_idx);
        *opt.cast::<u8>()
            .add(crate::options::OPTION_VAR)
            .cast::<*const c_void>()
    }
}

/// Checks multibyte `mb_isalpha` for `reovim-storage::paths::tree`.
#[unsafe(export_name = "reovim_upcall_l2_path_mb_isalpha")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_mb_isalpha(c: i32) -> bool {
    // SAFETY: `reovim_mbyte_host` is a static immutable host descriptor.
    unsafe {
        crate::value::mbyte::reovim_mb_isalpha(c, &crate::value::mbyte::retired::reovim_mbyte_host)
    }
}

/// Converts a codepoint to uppercase for `reovim-storage::paths::compare`.
#[unsafe(export_name = "reovim_upcall_l2_path_mb_toupper")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_mb_toupper(c: i32) -> i32 {
    // SAFETY: `reovim_mbyte_host` is a static immutable host descriptor.
    unsafe {
        crate::value::mbyte::reovim_mb_toupper(c, &crate::value::mbyte::retired::reovim_mbyte_host)
    }
}

/// Case-insensitive string compare for `reovim-storage::paths::compare`.
#[unsafe(export_name = "reovim_upcall_l2_path_mb_strcmp_ic")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_mb_strcmp_ic(
    ic: bool,
    a: *const u8,
    b: *const u8,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated strings.
    unsafe {
        crate::value::mbyte::reovim_mb_strcmp_ic(
            ic,
            a,
            b,
            1024,
            crate::text_unicode::reovim_utf8proc_decompose_casefold,
            crate::ffi::libc_ext::strcmp,
        )
    }
}

/// Returns whether Arabic shaping is enabled for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_arabic_shaping")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_arabic_shaping() -> bool {
    crate::value::mbyte::MbyteHost::arabic_shaping()
}

/// Returns mutable pointer to `emsg_off` for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_emsg_off_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_emsg_off_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::emsg_off).cast()
}

/// Returns mutable pointer to `emsg_silent` for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_emsg_silent_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_emsg_silent_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::emsg_silent).cast()
}

/// Fixes filename case on case-insensitive filesystems for `reovim-storage::paths::resolve`.
#[unsafe(export_name = "reovim_upcall_l2_path_fix_case")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_fix_case(name: *mut u8) {
    // SAFETY: Caller passes valid writable NUL-terminated path buffer.
    unsafe { crate::paths::retired::entry_path_fix_case(name) }
}

/// Executes a compiled regex with explicit `ic` flag for `reovim-storage::paths`.
#[unsafe(export_name = "reovim_upcall_l2_path_regexec_ic")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_regexec_ic(
    prog: *mut c_void,
    ic: bool,
    line: *mut u8,
) -> bool {
    // SAFETY: Caller passes valid compiled `Prog` and NUL-terminated subject string.
    unsafe {
        let mut m: crate::value::abi_types::Match = core::mem::zeroed();
        m.ic = ic;
        m.prog = prog.cast();
        crate::upcalls_l3::reovim_upcall_l3_vim_regexec_string(&mut m, line, 0, false)
    }
}

/// Converts a codepoint to lowercase for `reovim-storage::paths::file_search::state`.
#[unsafe(export_name = "reovim_upcall_l2_path_mb_tolower")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_path_mb_tolower(c: i32) -> i32 {
    // SAFETY: `reovim_mbyte_host` is a static immutable host descriptor.
    unsafe {
        crate::value::mbyte::reovim_mb_tolower(c, &crate::value::mbyte::retired::reovim_mbyte_host)
    }
}

/// Returns global `'cpoptions'` pointer for `reovim-storage::paths::file_search::init`.
#[unsafe(export_name = "reovim_upcall_l2_fs_p_cpo")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_p_cpo() -> *mut u8 {
    // SAFETY: `p_cpo` is a process-global option string pointer.
    unsafe { *(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>() }
}

/// Reports invalid path depth/syntax error for `reovim-storage::paths::file_search::init`.
#[unsafe(export_name = "reovim_upcall_l2_fs_init_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_init_error(invalid_depth: bool) {
    // SAFETY: Delegates directly to `paths::file_search::fs_init_error`.
    unsafe { crate::paths::file_search::fs_init_error(invalid_depth) }
}

/// Returns pointer to `STATE_HOST` for `reovim-storage::paths::file_search`.
#[unsafe(export_name = "reovim_upcall_l2_fs_state_host_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_state_host_ptr() -> *const c_void {
    crate::paths::file_search::state_host_ptr()
}
