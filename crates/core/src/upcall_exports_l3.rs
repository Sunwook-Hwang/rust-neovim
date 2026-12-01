//! Link-time upcall targets exported for L3 `reovim-text` (`R1b`).

use core::ffi::c_void;

/// # Safety
/// Returns the live global `curwin` pointer for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_curwin_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_curwin_ptr() -> *mut *mut c_void {
    crate::spell::retired::curwin_ptr()
}

/// # Safety
/// Returns the live global `p_verbose` pointer for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_p_verbose_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_verbose_ptr() -> *mut i64 {
    crate::spell::retired::p_verbose_ptr()
}

/// # Safety
/// Returns the live global `got_int` pointer for `reovim-text::spell_{wordtree,sugtable}`.
#[unsafe(export_name = "reovim_upcall_l3_got_int_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_got_int_ptr() -> *mut bool {
    crate::spell::retired::got_int_ptr()
}

/// # Safety
/// Forwards `reovim_veryfast_breakcheck` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_veryfast_breakcheck")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_veryfast_breakcheck() {
    // SAFETY: global OS input host is live during editor execution.
    unsafe { crate::input::os::reovim_veryfast_breakcheck(crate::runtime::os_input_host()) }
}

/// # Safety
/// Forwards `reovim_fast_breakcheck` for `reovim-text::spell_sugtable`.
#[unsafe(export_name = "reovim_upcall_l3_fast_breakcheck")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_fast_breakcheck() {
    // SAFETY: global OS input host is live during editor execution.
    unsafe { crate::input::os::reovim_fast_breakcheck(crate::runtime::os_input_host()) }
}

/// # Safety
/// Forwards `utfc_ptr2len` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_utfc_ptr2len")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_utfc_ptr2len(p: *const u8) -> i32 {
    // SAFETY: caller guarantees `p` is a valid NUL-terminated UTF-8 byte sequence.
    unsafe { crate::os_shell::utfc_ptr2len(p) }
}

/// # Safety
/// Forwards `reovim_spell_wordtree_compressing` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordtree_compressing")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordtree_compressing() {
    // SAFETY: editor message and UI hosts are initialized before spell compression.
    unsafe { crate::spell::retired::reovim_spell_wordtree_compressing() }
}

/// # Safety
/// Forwards `reovim_spell_wordtree_compressed` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordtree_compressed")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordtree_compressed(
    spin: *mut c_void,
    name: *const u8,
    n: i32,
    tot: i32,
    perc: i64,
) {
    // SAFETY: caller guarantees valid `spin` pointer and NUL-terminated `name`.
    unsafe { crate::spell::retired::reovim_spell_wordtree_compressed(spin, name, n, tot, perc) }
}

/// # Safety
/// Forwards `reovim_spell_sugtable_append` for `reovim-text::spell_sugtable`.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugtable_append")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_sugtable_append(
    buf: *mut c_void,
    lnum: i32,
    line: *mut u8,
    len: i32,
) -> bool {
    // SAFETY: caller guarantees valid buffer pointer and line slice contract.
    unsafe { crate::spell::retired::reovim_spell_sugtable_append(buf, lnum, line, len) }
}

/// # Safety
/// Forwards `reovim_spell_casefold` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_spell_casefold")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_casefold(
    w: *const c_void,
    p: *const u8,
    n: i32,
    b: *mut u8,
    z: i32,
) -> i32 {
    // SAFETY: caller guarantees valid window pointer and input/output buffers.
    unsafe { crate::spell::characters::reovim_spell_casefold(w, p, n, b, z) }
}

/// # Safety
/// Forwards `reovim_spell_caps` for `reovim-text::spell_wordtree`.
#[unsafe(export_name = "reovim_upcall_l3_spell_caps")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_caps(w: *const u8, e: *const u8) -> i32 {
    // SAFETY: caller guarantees `[w, e)` is a valid readable UTF-8 slice.
    unsafe { crate::spell::characters::reovim_spell_caps(w, e) }
}

/// # Safety
/// Forwards `reovim_spell_dictionary_open` for `reovim-text::spell_sugtable`.
#[unsafe(export_name = "reovim_upcall_l3_spell_dictionary_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_dictionary_open() -> *mut c_void {
    // SAFETY: editor buffer table is initialized before building suggestion tables.
    unsafe { crate::spell::dictionary::reovim_spell_dictionary_open() }
}
