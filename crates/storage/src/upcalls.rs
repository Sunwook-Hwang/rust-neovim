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
}
