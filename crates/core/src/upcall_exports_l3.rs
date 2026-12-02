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
/// Returns the live global `curbuf` pointer for `reovim-text::spell_characters`.
#[unsafe(export_name = "reovim_upcall_l3_curbuf_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_curbuf_ptr() -> *mut *mut c_void {
    crate::spell::retired::curbuf_ptr()
}

/// # Safety
/// Returns the live global `firstbuf` pointer for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_firstbuf_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_firstbuf_ptr() -> *mut *mut c_void {
    crate::spell::retired::firstbuf_ptr()
}

/// # Safety
/// Returns the live global `firstwin` pointer for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_firstwin_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_firstwin_ptr() -> *mut *mut c_void {
    crate::spell::retired::firstwin_ptr()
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
/// Forwards `reovim_os_remove` for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_os_remove")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_os_remove(path: *const u8) -> i32 {
    // SAFETY: caller guarantees NUL-terminated `path`.
    unsafe { crate::filesystem::operations::reovim_os_remove(path) }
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
/// Forwards `reovim_storage_open` for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_storage_open")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_storage_open(b: *mut c_void) -> i32 {
    // SAFETY: caller guarantees `b` points to a newly allocated buffer struct.
    unsafe {
        crate::storage::memline::lifecycle::reovim_storage_open(
            b,
            crate::spell::retired::storage_lifecycle_host() as *const _,
        )
    }
}

/// # Safety
/// Forwards `reovim_storage_open_file` for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_storage_open_file")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_storage_open_file(b: *mut c_void) {
    // SAFETY: caller guarantees `b` points to a live buffer struct.
    unsafe {
        crate::storage::memline::lifecycle::reovim_storage_open_file(
            b,
            crate::spell::retired::storage_lifecycle_host() as *const _,
        );
    }
}

/// # Safety
/// Forwards `reovim_storage_close` for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_storage_close")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_storage_close(b: *mut c_void, del: i32) {
    // SAFETY: caller guarantees `b` points to a live buffer struct.
    unsafe {
        crate::storage::memline::lifecycle::reovim_storage_close(
            b,
            del,
            crate::spell::retired::storage_lifecycle_host() as *const _,
        );
    }
}

/// # Safety
/// Forwards `reovim_regex_exec_program` for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_regex_exec_program")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_exec_program(
    prog: *mut *mut reovim_text::regex_types::Prog,
    ic: bool,
    line: *const u8,
    col: i32,
) -> bool {
    // SAFETY: caller guarantees valid `prog` pointer and NUL-terminated `line`.
    unsafe {
        crate::regex::boundaries::reovim_regex_exec_program(
            prog,
            ic,
            line,
            col,
            &raw const crate::regex::reovim_regex_boundary_host,
        )
    }
}

/// # Safety
/// Forwards `reovim_spell_language_parse_direct` for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_spell_language_parse_direct")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_language_parse_direct(w: *mut c_void) {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe {
        crate::spell::language::reovim_spell_language_parse_direct(w);
    }
}

/// # Safety
/// Logs a memline open failure for `reovim-text::spell_dictionary`.
#[unsafe(export_name = "reovim_upcall_l3_log_open_memline_err")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_log_open_memline_err(line: u32) {
    // SAFETY: static C string literals.
    unsafe {
        crate::logging::log_cstr(
            4,
            core::ptr::null(),
            c"open_buffer",
            line,
            true,
            c"Error opening a new memline",
        );
    }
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

/// # Safety
/// Forwards `fileio::vim_fgets` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_vim_fgets")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_vim_fgets(
    buf: *mut u8,
    size: i32,
    fp: *mut c_void,
) -> bool {
    // SAFETY: caller guarantees `buf` holds `size` bytes and `fp` is a valid `FILE*`.
    unsafe { crate::fileio::vim_fgets(buf, size, fp) }
}

/// # Safety
/// Forwards `reovim_line_breakcheck` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_line_breakcheck")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_line_breakcheck() {
    // SAFETY: global OS input host is live during editor execution.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck() }
}

/// # Safety
/// Forwards `reovim_enc_canonize` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_enc_canonize")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_enc_canonize(enc: *const u8) -> *mut u8 {
    // SAFETY: caller guarantees NUL-terminated `enc`.
    unsafe {
        crate::value::mbyte::reovim_enc_canonize(
            enc.cast_mut(),
            &raw const crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// # Safety
/// Forwards `reovim_spell_affix_reading` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_spell_affix_reading")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_affix_reading(
    spin: *mut c_void,
    fname: *const u8,
) {
    // SAFETY: caller guarantees valid `spin` and NUL-terminated `fname`.
    unsafe { crate::spell::retired::reovim_spell_affix_reading(spin, fname) }
}

/// # Safety
/// Forwards `reovim_spell_affix_conv_active` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_spell_affix_conv_active")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_affix_conv_active(
    spin: *mut c_void,
) -> bool {
    // SAFETY: caller guarantees valid `spin`.
    unsafe { crate::spell::retired::reovim_spell_affix_conv_active(spin) }
}

/// # Safety
/// Forwards `reovim_spell_affix_convert` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_spell_affix_convert")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_affix_convert(
    spin: *mut c_void,
    line: *mut u8,
) -> *mut u8 {
    // SAFETY: caller guarantees valid `spin` and NUL-terminated `line`.
    unsafe { crate::spell::retired::reovim_spell_affix_convert(spin, line) }
}

/// # Safety
/// Forwards `reovim_spell_affix_conv_setup_failed` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_spell_affix_conv_setup_failed")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_affix_conv_setup_failed(
    spin: *mut c_void,
    enc: *mut u8,
) -> bool {
    // SAFETY: caller guarantees valid `spin` and NUL-terminated `enc`.
    unsafe { crate::spell::retired::reovim_spell_affix_conv_setup_failed(spin, enc) }
}

/// # Safety
/// Forwards `reovim_spell_affix_conv_fail` for `reovim-text::spell_affix`.
#[unsafe(export_name = "reovim_upcall_l3_spell_affix_conv_fail")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_affix_conv_fail(spin: *mut c_void) {
    // SAFETY: caller guarantees valid `spin`.
    unsafe { crate::spell::retired::reovim_spell_affix_conv_fail(spin) }
}

/// # Safety
/// Forwards `message::smsg_bytes` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_bytes")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_bytes(ptr: *const u8, len: usize) {
    // SAFETY: caller guarantees `[ptr, ptr + len)` is a valid byte slice.
    unsafe {
        crate::message::smsg_bytes(0, core::slice::from_raw_parts(ptr, len));
    }
}

/// # Safety
/// Forwards 1-string `message::smsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_s")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_s(fmt: *const u8, s1: *const u8) {
    // SAFETY: caller guarantees NUL-terminated format and string argument.
    unsafe {
        crate::message::smsg_fmt(0, fmt, &[crate::message::FormatArg::Str(s1)]);
    }
}

/// # Safety
/// Forwards 2-string `message::smsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_ss")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_ss(
    fmt: *const u8,
    s1: *const u8,
    s2: *const u8,
) {
    // SAFETY: caller guarantees NUL-terminated format and string arguments.
    unsafe {
        crate::message::smsg_fmt(
            0,
            fmt,
            &[
                crate::message::FormatArg::Str(s1),
                crate::message::FormatArg::Str(s2),
            ],
        );
    }
}

/// # Safety
/// Forwards 3-string `message::smsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_sss")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_sss(
    fmt: *const u8,
    s1: *const u8,
    s2: *const u8,
    s3: *const u8,
) {
    // SAFETY: caller guarantees NUL-terminated format and string arguments.
    unsafe {
        crate::message::smsg_fmt(
            0,
            fmt,
            &[
                crate::message::FormatArg::Str(s1),
                crate::message::FormatArg::Str(s2),
                crate::message::FormatArg::Str(s3),
            ],
        );
    }
}

/// # Safety
/// Forwards `(str, u64)` `message::smsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_su")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_su(fmt: *const u8, s1: *const u8, n: u64) {
    // SAFETY: caller guarantees NUL-terminated format and string argument.
    unsafe {
        crate::message::smsg_fmt(
            0,
            fmt,
            &[
                crate::message::FormatArg::Str(s1),
                crate::message::FormatArg::Unsigned(n),
            ],
        );
    }
}

/// # Safety
/// Forwards `(str, u64, str)` `message::smsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_sus")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_sus(
    fmt: *const u8,
    s1: *const u8,
    n: u64,
    s2: *const u8,
) {
    // SAFETY: caller guarantees NUL-terminated format and string arguments.
    unsafe {
        crate::message::smsg_fmt(
            0,
            fmt,
            &[
                crate::message::FormatArg::Str(s1),
                crate::message::FormatArg::Unsigned(n),
                crate::message::FormatArg::Str(s2),
            ],
        );
    }
}

/// # Safety
/// Forwards `(u64, str)` `message::smsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_us")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_us(fmt: *const u8, n: u64, s1: *const u8) {
    // SAFETY: caller guarantees NUL-terminated format and string argument.
    unsafe {
        crate::message::smsg_fmt(
            0,
            fmt,
            &[
                crate::message::FormatArg::Unsigned(n),
                crate::message::FormatArg::Str(s1),
            ],
        );
    }
}

/// # Safety
/// Forwards `reovim_os_time` for `reovim-text::spell_wordfile`.
#[unsafe(export_name = "reovim_upcall_l3_os_time")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_os_time() -> u64 {
    // SAFETY: OS wall-clock query has no pointer preconditions.
    unsafe { crate::os_time::reovim_os_time() }
}

/// # Safety
/// Forwards `reovim_spell_wordfile_reading_dic` for `reovim-text::spell_wordfile`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordfile_reading_dic")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordfile_reading_dic(
    spin: *mut c_void,
    fname: *const u8,
) {
    // SAFETY: caller guarantees valid `spin` and NUL-terminated `fname`.
    unsafe { crate::spell::retired::reovim_spell_wordfile_reading_dic(spin, fname) }
}

/// # Safety
/// Forwards `reovim_spell_wordfile_reading_words` for `reovim-text::spell_wordfile`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordfile_reading_words")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordfile_reading_words(
    spin: *mut c_void,
    fname: *const u8,
) {
    // SAFETY: caller guarantees valid `spin` and NUL-terminated `fname`.
    unsafe { crate::spell::retired::reovim_spell_wordfile_reading_words(spin, fname) }
}

/// # Safety
/// Forwards `reovim_spell_wordfile_progress` for `reovim-text::spell_wordfile`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordfile_progress")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordfile_progress(
    lnum: i32,
    count: i32,
    w: *const u8,
) {
    // SAFETY: caller guarantees NUL-terminated word `w`.
    unsafe { crate::spell::retired::reovim_spell_wordfile_progress(lnum, count, w) }
}

/// # Safety
/// Forwards `reovim_spell_wordfile_ignored` for `reovim-text::spell_wordfile`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordfile_ignored")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordfile_ignored(
    spin: *mut c_void,
    count: i32,
) {
    // SAFETY: caller guarantees valid `spin`.
    unsafe { crate::spell::retired::reovim_spell_wordfile_ignored(spin, count) }
}
