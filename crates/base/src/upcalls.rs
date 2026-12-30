//! Link-time downcalls from L0 `reovim-base` to higher layers (`R1b`).
//!
//! Every symbol here is already exported with `#[unsafe(no_mangle)]` by `reovim-core`, so
//! linking resolves a direct call with no hook table, no init order and zero `nm -gU` diff.
//! All four run only on the allocator's out-of-memory path. Signatures are checked at
//! compile time in `reovim-core`'s `upcall_checks.rs`.

use crate::cstr_arg::CStrArg;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "Rust" {
    /// The value of an environment variable, `None` when it is unset or empty.
    pub safe fn reovim_upcall_l0_getenv(name: &core::ffi::CStr) -> Option<Vec<u8>>;
    /// How two file names compare, with 'fileignorecase' and the separators of this system.
    pub safe fn reovim_upcall_l0_compare_names(first: &[u8], second: &[u8]) -> i32;
    /// `siemsg_bytes(...)` callback for `hashtab` internal error reporting.
    pub safe fn reovim_upcall_l0_siemsg_bytes(text: &[u8]);
    /// `semsg_bytes(...)` callback for error reporting.
    pub safe fn reovim_upcall_l0_semsg_bytes(text: &[u8]);
    /// `get_var_value(name)` copy for `keycodes_retired`.
    pub safe fn reovim_upcall_l4e_v_variable_text(
        name: &core::ffi::CStr,
    ) -> Option<std::ffi::CString>;
}

unsafe extern "C-unwind" {
    /// `clear_sb_text(all)` of `message.c`: drop the scrollback to free memory.
    pub safe fn clear_sb_text(all: bool);
    /// `mf_release_all()` of `memfile.c`: release unused memfile blocks.
    pub safe fn mf_release_all() -> bool;
    /// `emsg(text)` of `message.c`.
    pub safe fn emsg(text: CStrArg<'_>) -> bool;
    /// `preserve_exit(errmsg)` of `main.c`. Defined as `extern "C"`; it never returns or
    /// unwinds, so calling it through a `C-unwind` declaration is sound.
    pub safe fn preserve_exit(errmsg: Option<CStrArg<'_>>) -> !;
    /// `WLOG(...)` callback for `garray_retired::reovim_array_warn`.
    pub safe fn reovim_upcall_l0_array_warn(kind: i32, a: usize, b: usize);
    /// `vim_isprintc(c)` of `value/expression/text_retired.rs`.
    pub safe fn vim_isprintc(c: i32) -> bool;
    /// Writes the text shown for `c` into `text`, up to a NUL.
    pub safe fn reovim_upcall_l4e_t_transchar(c: i32, text: &mut [u8; 11]);
}

/// Emits an error message already in its final form (nvim's `semsg`).
pub fn semsg(text: &[u8]) {
    reovim_upcall_l0_semsg_bytes(text);
}

/// Emits an error message (nvim's `emsg`).
pub fn emsg_cstr(msg: &core::ffi::CStr) {
    semsg(msg.to_bytes());
}

/// Emits an internal error message (nvim's `siemsg`).
pub fn siemsg(text: &[u8]) {
    reovim_upcall_l0_siemsg_bytes(text);
}

/// Emits an internal error message (nvim's `iemsg`).
pub fn iemsg_cstr(msg: &core::ffi::CStr) {
    siemsg(msg.to_bytes());
}

/// Returns current wall-clock Unix timestamp in seconds.
pub fn os_time_secs() -> u64 {
    calendar_seconds().max(0).cast_unsigned()
}

/// Seconds since 1970, below 0 on a clock that is set before. Every change of the text and every
/// yank asks for it: `time()` is the cheapest clock of the system.
#[cfg(unix)]
pub fn calendar_seconds() -> i64 {
    crate::libc_ext::time(None)
}

/// Seconds since 1970, below 0 on a clock that is set before.
#[cfg(not(unix))]
pub fn calendar_seconds() -> i64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}
