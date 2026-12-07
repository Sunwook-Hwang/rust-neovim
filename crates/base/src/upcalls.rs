//! Link-time downcalls from L0 `reovim-base` to higher layers (`R1b`).
//!
//! Every symbol here is already exported with `#[unsafe(no_mangle)]` by `reovim-core`, so
//! linking resolves a direct call with no hook table, no init order and zero `nm -gU` diff.
//! All four run only on the allocator's out-of-memory path. Signatures are checked at
//! compile time in `reovim-core`'s `upcall_checks.rs`.

use core::ffi::{c_char, c_int};

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    /// `clear_sb_text(all)` of `message.c`: drop the scrollback to free memory.
    pub fn clear_sb_text(all: bool);
    /// `mf_release_all()` of `memfile.c`: release unused memfile blocks.
    pub fn mf_release_all() -> bool;
    /// `emsg(text)` of `message.c`.
    pub fn emsg(text: *const u8) -> bool;
    /// `preserve_exit(errmsg)` of `main.c`. Defined as `extern "C"`; it never returns or
    /// unwinds, so calling it through a `C-unwind` declaration is sound.
    pub fn preserve_exit(errmsg: *const c_char) -> !;
    /// `path_fnamecmp(a, b)` of `paths/retired.rs`.
    pub fn path_fnamecmp(a: *const u8, b: *const u8) -> i32;
    /// `WLOG(...)` callback for `garray_retired::reovim_array_warn`.
    pub fn reovim_upcall_l0_array_warn(kind: i32, a: usize, b: usize);
    /// `siemsg_bytes(...)` callback for `hashtab` internal error reporting.
    pub fn reovim_upcall_l0_siemsg_bytes(ptr: *const u8, len: usize);
    /// `vim_isprintc(c)` of `value/expression/text_retired.rs`.
    pub fn vim_isprintc(c: i32) -> bool;
    /// `get_var_value(name)` callback for `keycodes_retired`.
    pub fn reovim_upcall_l4e_v_get_var_value(name: *const u8) -> *mut u8;
    /// `transchar(c)` callback for `keycodes_retired`.
    pub fn reovim_upcall_l4e_t_transchar(c: i32) -> *mut u8;
    /// `utf_composinglike(p1, p2, state)` callback for `keycodes_retired`.
    pub fn reovim_upcall_l0_utf_composinglike(
        p1: *const u8,
        p2: *const u8,
        state: *mut i32,
    ) -> bool;
    /// `reovim_log_path_init(...)` callback for `logging_records`.
    pub fn reovim_upcall_l0_log_path_init(
        path: *mut c_char,
        capacity: usize,
        state_home: c_int,
        warn: unsafe extern "C" fn(*const c_char, c_int),
    );
    /// `reovim_os_exepath(buf, size)` callback for `logging_trace`.
    pub fn reovim_upcall_l0_os_exepath(buf: *mut u8, size: *mut usize) -> i32;
    /// `reovim_os_getenv_noalloc(name)` callback for `environment_users`.
    pub fn reovim_upcall_l0_os_getenv_noalloc(name: *const u8) -> *const u8;
    /// `semsg_bytes(ptr, len)` callback for `environment_{identity,users}` on Windows.
    pub fn reovim_upcall_l0_semsg_bytes(ptr: *const u8, len: usize);
    /// `utf16_to_utf8(...)` callback for `environment_{identity,users}` on Windows.
    #[cfg(windows)]
    pub fn reovim_upcall_l0_utf16_to_utf8(
        input: *const u16,
        length: i32,
        output: *mut *mut u8,
    ) -> i32;
    /// `escape_text(text, esc_chars, cc, bsl)` callback for `os_shell_argv`.
    pub fn reovim_upcall_l0_escape_text(
        text: *const u8,
        esc_chars: *const u8,
        cc: c_char,
        bsl: bool,
    ) -> *mut u8;
}

/// Emits a NUL-terminated error message via `reovim_upcall_l0_semsg_bytes`.
///
/// # Safety
/// `msg` must point to a valid NUL-terminated byte string.
pub unsafe fn emsg_cstr(msg: *const u8) {
    // SAFETY: Caller guarantees `msg` is a valid NUL-terminated C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(msg.cast()).to_bytes() };
    // SAFETY: `bytes` is a valid readable slice for the duration of the upcall.
    unsafe { reovim_upcall_l0_semsg_bytes(bytes.as_ptr(), bytes.len()) };
}

/// Emits a NUL-terminated internal error message via `reovim_upcall_l0_siemsg_bytes`.
///
/// # Safety
/// `msg` must point to a valid NUL-terminated byte string.
pub unsafe fn iemsg_cstr(msg: *const u8) {
    // SAFETY: Caller guarantees `msg` is a valid NUL-terminated C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(msg.cast()).to_bytes() };
    // SAFETY: `bytes` is a valid readable slice for the duration of the upcall.
    unsafe { reovim_upcall_l0_siemsg_bytes(bytes.as_ptr(), bytes.len()) };
}

/// Returns current wall-clock Unix timestamp in seconds.
pub fn os_time_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
