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
/// Forwards `reovim_spell_dictionary_open` for `reovim-text::spell_sugtable`.
#[unsafe(export_name = "reovim_upcall_l3_spell_dictionary_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_dictionary_open() -> *mut c_void {
    // SAFETY: editor buffer table is initialized before building suggestion tables.
    unsafe { crate::spell::dictionary::reovim_spell_dictionary_open() }
}

/// # Safety
/// Returns the live global `curbuf` pointer for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_curbuf_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_curbuf_ptr() -> *mut *mut c_void {
    crate::spell::retired::curbuf_ptr()
}

/// # Safety
/// Returns the live global `p_enc` pointer for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_p_enc_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_enc_ptr() -> *mut *mut u8 {
    crate::spell::retired::p_enc_ptr()
}

/// # Safety
/// Returns the live global `p_arshape` pointer for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_p_arshape_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_arshape_ptr() -> *mut i32 {
    crate::spell::retired::p_arshape_ptr()
}

/// # Safety
/// Returns the live global `p_tbidi` pointer for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_p_tbidi_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_tbidi_ptr() -> *mut i32 {
    crate::spell::retired::p_tbidi_ptr()
}

/// # Safety
/// Forwards `reovim_mb_isupper` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_mb_isupper")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_mb_isupper(c: i32) -> bool {
    // SAFETY: `reovim_mbyte_host` is a static live host table.
    unsafe {
        crate::value::mbyte::reovim_mb_isupper(
            c,
            &raw const crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// # Safety
/// Forwards `reovim_mb_islower` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_mb_islower")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_mb_islower(c: i32) -> bool {
    // SAFETY: `reovim_mbyte_host` is a static live host table.
    unsafe {
        crate::value::mbyte::reovim_mb_islower(
            c,
            &raw const crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// # Safety
/// Forwards `reovim_mb_toupper` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_mb_toupper")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_mb_toupper(c: i32) -> i32 {
    // SAFETY: `reovim_mbyte_host` is a static live host table.
    unsafe {
        crate::value::mbyte::reovim_mb_toupper(
            c,
            &raw const crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// # Safety
/// Forwards `reovim_utf_head_off` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_utf_head_off")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_utf_head_off(
    base: *const u8,
    p: *const u8,
) -> i32 {
    // SAFETY: caller guarantees `base <= p` within a live UTF-8 buffer.
    unsafe {
        crate::value::mbyte::reovim_utf_head_off(
            base,
            p,
            &raw const crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// # Safety
/// Forwards `reovim_utf_class` with `reovim_unicode_property` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_utf_class")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_utf_class(c: i32, chartab: *const u64) -> i32 {
    // SAFETY: caller guarantees `chartab` points to the active buffer's character table.
    unsafe {
        reovim_base::unicode::reovim_utf_class(
            c,
            chartab,
            crate::value::mbyte::retired::reovim_unicode_property,
        )
    }
}

/// # Safety
/// Forwards `message::emsg` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_emsg")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_emsg(s: *const u8) {
    // SAFETY: caller guarantees `s` is a valid NUL-terminated error message.
    unsafe {
        crate::message::emsg(s);
    }
}

/// # Safety
/// Forwards `options::reovim_valid_name` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_valid_name")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_valid_name(
    val: *const u8,
    list: *const u8,
) -> bool {
    // SAFETY: caller guarantees NUL-terminated `val` and `list`.
    unsafe {
        crate::options::reovim_valid_name(
            val,
            list,
            &raw const crate::options::retired::REOVIM_OPTION_HOST.0,
        )
    }
}

/// # Safety
/// Forwards `options::reovim_copy_option_part` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_copy_option_part")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_copy_option_part(
    option: *mut *mut u8,
    buf: *mut u8,
    maxlen: usize,
    sep_chars: *mut u8,
) -> usize {
    // SAFETY: caller guarantees valid option pointer, output buffer of `maxlen` bytes, and `sep_chars`.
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

/// # Safety
/// Forwards `text::reovim_text_fname` using `reovim_text_host` for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_text_fname")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_text_fname(c: i32) -> bool {
    // SAFETY: `reovim_text_host` is a static live host table.
    unsafe {
        reovim_base::text::reovim_text_fname(
            c,
            crate::value::expression::text::retired::reovim_text_host.chartab(),
        )
    }
}
