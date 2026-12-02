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
    unsafe { crate::input::os::reovim_veryfast_breakcheck(crate::host_tables::os_input()) }
}

/// # Safety
/// Forwards `reovim_fast_breakcheck` for `reovim-text::spell_sugtable`.
#[unsafe(export_name = "reovim_upcall_l3_fast_breakcheck")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_fast_breakcheck() {
    // SAFETY: global OS input host is live during editor execution.
    unsafe { crate::input::os::reovim_fast_breakcheck(crate::host_tables::os_input()) }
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

/// # Safety
/// Forwards `reovim_os_fopen` for `reovim-text::spell_write`.
#[unsafe(export_name = "reovim_upcall_l3_os_fopen")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_os_fopen(
    path: *const u8,
    flags: *const u8,
) -> *mut c_void {
    // SAFETY: caller guarantees NUL-terminated `path` and `flags`.
    unsafe { crate::filesystem::reovim_os_fopen(path, flags) }
}

/// # Safety
/// Forwards single-string `message::semsg_fmt` for `reovim-text::spell_write`.
#[unsafe(export_name = "reovim_upcall_l3_semsg_str")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_semsg_str(fmt: *const u8, arg: *const u8) {
    // SAFETY: caller guarantees NUL-terminated format and string argument.
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Str(arg)]);
    }
}

/// # Safety
/// Forwards `reovim_spell_dictionary_count_word` for `reovim-text::spell_lookup`.
#[unsafe(export_name = "reovim_upcall_l3_spell_dictionary_count_word")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_dictionary_count_word(
    p: *mut reovim_text::spell_models::Slang,
    w: *mut u8,
    n: i32,
    c: u8,
) {
    // SAFETY: caller guarantees valid `Slang` pointer and word buffer.
    unsafe { crate::spell::dictionary::reovim_spell_dictionary_count_word(p, w, n, c) }
}

/// # Safety
/// Forwards `reovim_spell_dictionary_compound_pattern` for `reovim-text::spell_lookup`.
#[unsafe(export_name = "reovim_upcall_l3_spell_dictionary_compound_pattern")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_dictionary_compound_pattern(
    p: *mut u8,
    n: i32,
    a: *mut reovim_base::garray::GArray,
) -> bool {
    // SAFETY: caller guarantees valid word buffer and growarray pointer.
    unsafe { crate::spell::dictionary::reovim_spell_dictionary_compound_pattern(p, n, a) }
}

/// # Safety
/// Forwards `reovim_spell_dictionary_compound` for `reovim-text::spell_lookup`.
#[unsafe(export_name = "reovim_upcall_l3_spell_dictionary_compound")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_dictionary_compound(
    p: *mut reovim_text::spell_models::Slang,
    w: *const u8,
    f: *const u8,
) -> bool {
    // SAFETY: caller guarantees valid `Slang` pointer and NUL-terminated strings.
    unsafe { crate::spell::dictionary::reovim_spell_dictionary_compound(p, w, f) }
}

/// # Safety
/// Forwards `reovim_spell_dictionary_compound_rule` for `reovim-text::spell_lookup`.
#[unsafe(export_name = "reovim_upcall_l3_spell_dictionary_compound_rule")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_dictionary_compound_rule(
    p: *mut reovim_text::spell_models::Slang,
    f: *const u8,
) -> bool {
    // SAFETY: caller guarantees valid `Slang` pointer and NUL-terminated flags string.
    unsafe { crate::spell::dictionary::reovim_spell_dictionary_compound_rule(p, f) }
}

/// # Safety
/// Forwards `reovim_spell_dictionary_prefix` for `reovim-text::spell_lookup`.
#[unsafe(export_name = "reovim_upcall_l3_spell_dictionary_prefix")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_dictionary_prefix(
    n: i32,
    i: i32,
    f: i32,
    w: *mut u8,
    p: *mut reovim_text::spell_models::Slang,
    r: bool,
) -> i32 {
    // SAFETY: caller guarantees valid `Slang` pointer and word buffer.
    unsafe { crate::spell::dictionary::reovim_spell_dictionary_prefix(n, i, f, w, p, r) }
}

/// # Safety
/// Executes `reovim_regex_exec` on `*prog` against `input`, updating `*prog` and `*cap`.
#[unsafe(export_name = "reovim_upcall_l3_regex_exec_cap")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_exec_cap(
    prog: *mut *mut reovim_text::regex_types::Prog,
    input: *mut u8,
    cap: *mut i32,
) {
    // SAFETY: caller guarantees valid `prog`, `input`, and `cap` pointers.
    unsafe {
        let mut matched: crate::regex::Match = core::mem::zeroed();
        matched.prog = *prog;
        matched.ic = false;
        let result = crate::regex::boundaries::reovim_regex_exec(
            &mut matched,
            input,
            0,
            &raw const crate::regex::reovim_regex_boundary_host,
        );
        *prog = matched.prog;
        if result {
            *cap = matched.end[0].offset_from(input) as i32;
        }
    }
}
