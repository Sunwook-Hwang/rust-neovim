//! Link-time downcalls from L2 `reovim-storage` to higher layers (`R1b`).
//!
//! Every symbol here is either already exported with `#[unsafe(no_mangle)]` or defined as a
//! `reovim_upcall_l2_*` target in `reovim-core`, so linking resolves a direct call with zero
//! `nm -gU` diff. Exact signatures are verified at compile time in `reovim-core`'s
//! `upcall_checks.rs`.

use core::ffi::c_void;
use reovim_base::array_host::GArray;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    /// `ga_init(gap, itemsize, growsize)` of `garray_retired.rs`.
    pub fn ga_init(gap: *mut GArray, itemsize: i32, growsize: i32);
    /// `ga_concat_len(gap, s, len)` of `garray_retired.rs`.
    pub fn ga_concat_len(gap: *mut GArray, s: *const u8, len: usize);
    /// `read_eintr` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_read_eintr(fd: i32, buf: *mut c_void, size: usize) -> isize;
    /// `write_eintr` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_write_eintr(fd: i32, buf: *mut c_void, size: usize) -> isize;
    /// `os_open` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_open(path: *const u8, flags: i32, mode: i32) -> i32;
    /// `os_fsync` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_fsync(fd: i32) -> i32;
    /// `os_remove` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_remove(path: *const u8) -> i32;
    /// `block_size` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_block_size(fd: i32) -> u64;
    /// `link_exists` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_link_exists(name: *const u8) -> bool;
    /// `cloexec` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_cloexec(fd: i32);
    /// `os_breakcheck` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_breakcheck();
    /// `os_char_avail` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_os_char_avail() -> bool;
    /// `FullName_save` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_full_name_save(fname: *const u8, force: bool) -> *mut u8;
    /// `ml_get_buf` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    /// `ml_open_file` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_ml_open_file(buf: *mut c_void);
    /// `error` callback for `memfile`.
    pub fn reovim_upcall_l2_mf_error(kind: i32);
    /// `diff::compare::cluster` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_cluster(p: *const u8) -> i32;
    /// `diff::compare::fold` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_fold(code: i32) -> i32;
    /// `diff::hunk::reovim_xdiff_out` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_xdiff_out(
        sa: i32,
        ca: i32,
        sb: i32,
        cb: i32,
        priv_: *mut c_void,
    ) -> i32;
    /// Read `memline::Lines.{count, flags}` for `diff_engine`.
    pub fn reovim_upcall_l2_diff_ml_lines_info(
        buffer: *mut c_void,
        count: *mut i32,
        flags: *mut i32,
    );
    /// `memline::reovim_ml_get_length` callback for `diff_engine`.
    pub fn reovim_upcall_l2_diff_ml_get_length(buffer: *mut c_void, lnum: i32) -> i32;
    /// `options::reovim_default_fileformat` callback for `fileio_read_lines`.
    pub fn reovim_upcall_l2_fileio_default_fileformat(read_host: *const c_void) -> i32;
    /// `options::reovim_set_fileformat` callback for `fileio_read_lines`.
    pub fn reovim_upcall_l2_fileio_set_fileformat(
        format: i32,
        flags: i32,
        read_host: *const c_void,
    );
    /// `storage::memline::reovim_ml_append_current` callback for `fileio_read_lines`.
    pub fn reovim_upcall_l2_fileio_ml_append_current(
        lnum: i32,
        line: *mut u8,
        len: i32,
        newfile: i32,
        read_host: *const c_void,
    ) -> i32;
    /// Run one `mbyte.iconv` step and report whether `errno == EINVAL` (incomplete).
    pub fn reovim_upcall_l2_fileio_iconv_step(
        read_host: *const c_void,
        fd: *mut c_void,
        input: *mut *const u8,
        left: *mut usize,
        output: *mut *mut u8,
        room: *mut usize,
        incomplete: *mut bool,
    ) -> usize;
    /// `value::mbyte::reovim_utf_head_off` callback for `fileio_read_decode`.
    pub fn reovim_upcall_l2_fileio_utf_head_off(
        read_host: *const c_void,
        base: *const u8,
        p: *const u8,
    ) -> i32;
    /// Read current buffer line count and binary flag for `fileio_read_decode`.
    pub fn reovim_upcall_l2_fileio_decode_context(
        read_host: *const c_void,
        line_count: *mut i32,
        is_binary: *mut bool,
    );
    pub fn reovim_upcall_l2_fs_os_close(fd: i32) -> i32;
    pub fn reovim_upcall_l2_fs_os_open_stdin_fd(saved: i32, stdin_: i32, errno: *mut i32) -> i32;
    pub fn reovim_upcall_l2_fs_os_read(
        fd: i32,
        eof: *mut bool,
        buf: *mut u8,
        len: usize,
        nonblocking: bool,
        errno: *mut i32,
    ) -> isize;
    pub fn reovim_upcall_l2_fs_os_write(
        fd: i32,
        buf: *const u8,
        len: usize,
        nonblocking: bool,
        errno: *mut i32,
    ) -> isize;
    #[cfg(unix)]
    pub fn reovim_upcall_l2_fs_os_readv(
        fd: i32,
        eof: *mut bool,
        iov: *mut reovim_base::libc_ext::Iovec,
        count: usize,
        nonblocking: bool,
        errno: *mut i32,
    ) -> isize;
    pub fn reovim_upcall_l2_fs_os_file_mkdir(path: *mut u8, mode: i32) -> i32;
    pub fn reovim_upcall_l2_fs_stdin_fd() -> i32;
}
