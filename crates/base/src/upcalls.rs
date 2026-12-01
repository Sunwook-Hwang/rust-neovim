//! Link-time downcalls from L0 `reovim-base` to higher layers (`R1b`).
//!
//! Every symbol here is already exported with `#[unsafe(no_mangle)]` by `reovim-core`, so
//! linking resolves a direct call with no hook table, no init order and zero `nm -gU` diff.
//! All four run only on the allocator's out-of-memory path. Signatures are checked at
//! compile time in `reovim-core`'s `upcall_checks.rs`.

use core::ffi::c_char;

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
    pub fn reovim_upcall_l0_get_var_value(name: *const u8) -> *mut u8;
    /// `transchar(c)` callback for `keycodes_retired`.
    pub fn reovim_upcall_l0_transchar(c: i32) -> *const u8;
    /// `utf_composinglike(p1, p2, state)` callback for `keycodes_retired`.
    pub fn reovim_upcall_l0_utf_composinglike(
        p1: *const u8,
        p2: *const u8,
        state: *mut i32,
    ) -> bool;
}
