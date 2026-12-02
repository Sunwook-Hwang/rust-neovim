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
/// Forwards `os_open` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_os_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_os_open(
    path: *const u8,
    flags: i32,
    mode: i32,
) -> i32 {
    // SAFETY: caller guarantees NUL-terminated path.
    unsafe { crate::filesystem::descriptors::reovim_os_open(path, flags, mode) }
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
    unsafe { crate::input::os::retired::os_breakcheck() }
}

/// # Safety
/// Forwards `os_char_avail` for `reovim-storage::memfile`.
#[unsafe(export_name = "reovim_upcall_l2_mf_os_char_avail")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_mf_os_char_avail() -> bool {
    // SAFETY: forwards to `input::os::retired::os_char_avail`.
    unsafe { crate::input::os::retired::os_char_avail() }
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
/// Forwards `diff::compare::cluster` for `reovim-storage::diff_engine`.
#[unsafe(export_name = "reovim_upcall_l2_diff_cluster")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_diff_cluster(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` points to a readable NUL-terminated UTF-8 string.
    unsafe { crate::diff::compare::cluster(p) }
}

/// # Safety
/// Forwards `diff::compare::fold` for `reovim-storage::diff_engine`.
#[unsafe(export_name = "reovim_upcall_l2_diff_fold")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_diff_fold(code: i32) -> i32 {
    // SAFETY: forwards to `diff::compare::fold`.
    unsafe { crate::diff::compare::fold(code) }
}

/// # Safety
/// Forwards `diff::hunk::reovim_xdiff_out` for `reovim-storage::diff_engine`.
#[unsafe(export_name = "reovim_upcall_l2_diff_xdiff_out")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_diff_xdiff_out(
    sa: i32,
    ca: i32,
    sb: i32,
    cb: i32,
    priv_: *mut c_void,
) -> i32 {
    // SAFETY: forwards to `diff::hunk::reovim_xdiff_out` with xdiff callback arguments.
    unsafe { crate::diff::hunk::reovim_xdiff_out(sa, ca, sb, cb, priv_) }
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
/// Forwards `filesystem::descriptors::reovim_os_close` for `reovim-storage::filesystem_buffered`.
#[unsafe(export_name = "reovim_upcall_l2_fs_os_close")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_os_close(fd: i32) -> i32 {
    // SAFETY: caller guarantees valid file descriptor `fd`.
    unsafe { crate::filesystem::descriptors::reovim_os_close(fd) }
}

/// # Safety
/// Forwards `reovim_os_open_stdin_fd` for `reovim-storage::filesystem_buffered`.
#[unsafe(export_name = "reovim_upcall_l2_fs_os_open_stdin_fd")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_os_open_stdin_fd(
    saved: i32,
    stdin_: i32,
    errno: *mut i32,
) -> i32 {
    // SAFETY: caller guarantees writable `errno`.
    unsafe { crate::filesystem::descriptors::reovim_os_open_stdin_fd(saved, stdin_, errno) }
}

/// # Safety
/// Forwards `reovim_os_read` for `reovim-storage::filesystem_buffered`.
#[unsafe(export_name = "reovim_upcall_l2_fs_os_read")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_os_read(
    fd: i32,
    eof: *mut bool,
    buf: *mut u8,
    len: usize,
    nonblocking: bool,
    errno: *mut i32,
) -> isize {
    // SAFETY: caller guarantees valid buffer of `len` bytes and writable `eof`/`errno`.
    unsafe { crate::filesystem::descriptors::reovim_os_read(fd, eof, buf, len, nonblocking, errno) }
}

/// # Safety
/// Forwards `reovim_os_write` for `reovim-storage::filesystem_buffered`.
#[unsafe(export_name = "reovim_upcall_l2_fs_os_write")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_os_write(
    fd: i32,
    buf: *const u8,
    len: usize,
    nonblocking: bool,
    errno: *mut i32,
) -> isize {
    // SAFETY: caller guarantees readable buffer of `len` bytes and writable `errno`.
    unsafe { crate::filesystem::descriptors::reovim_os_write(fd, buf, len, nonblocking, errno) }
}

/// # Safety
/// Forwards `reovim_os_readv` for `reovim-storage::filesystem_buffered`.
#[cfg(unix)]
#[unsafe(export_name = "reovim_upcall_l2_fs_os_readv")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_os_readv(
    fd: i32,
    eof: *mut bool,
    iov: *mut reovim_base::libc_ext::Iovec,
    count: usize,
    nonblocking: bool,
    errno: *mut i32,
) -> isize {
    // SAFETY: caller guarantees valid `iov` array of `count` entries and writable `eof`/`errno`.
    unsafe {
        crate::filesystem::descriptors::reovim_os_readv(fd, eof, iov, count, nonblocking, errno)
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
/// Reads the global `stdin_fd` value for `reovim-storage::filesystem_buffered`.
#[unsafe(export_name = "reovim_upcall_l2_fs_stdin_fd")]
pub unsafe extern "C-unwind" fn reovim_upcall_l2_fs_stdin_fd() -> i32 {
    // SAFETY: `stdin_fd` is a static global `i32`.
    unsafe { *(&raw const crate::startup::globals_retired::stdin_fd).cast::<i32>() }
}
