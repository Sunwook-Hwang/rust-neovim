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
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_veryfast_breakcheck() }
}

/// # Safety
/// Forwards `reovim_fast_breakcheck` for `reovim-text::spell_sugtable`.
#[unsafe(export_name = "reovim_upcall_l3_fast_breakcheck")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_fast_breakcheck() {
    // SAFETY: global OS input host is live during editor execution.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck() }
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

/// # Safety
/// Forwards `message::semsg_bytes` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_semsg_bytes")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_semsg_bytes(ptr: *const u8, len: usize) {
    // SAFETY: caller guarantees `[ptr, ptr + len)` is a valid byte slice.
    unsafe {
        crate::message::semsg_bytes(core::slice::from_raw_parts(ptr, len));
    }
}

/// # Safety
/// Forwards 2-string `message::semsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_semsg_ss")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_semsg_ss(
    fmt: *const u8,
    s1: *const u8,
    s2: *const u8,
) {
    // SAFETY: caller guarantees NUL-terminated format and string arguments.
    unsafe {
        crate::message::semsg_fmt(
            fmt,
            &[
                crate::message::FormatArg::Str(s1),
                crate::message::FormatArg::Str(s2),
            ],
        );
    }
}

/// # Safety
/// Forwards `paths::path_tail` for `reovim-text::spell_file_read`.
#[unsafe(export_name = "reovim_upcall_l3_path_tail")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_path_tail(fname: *const u8) -> *mut u8 {
    // SAFETY: caller guarantees NUL-terminated `fname`.
    unsafe { crate::paths::path_tail(fname.cast_mut()) }
}

/// # Safety
/// Forwards `runtime::reovim_estack_push` for `reovim-text::spell_file_read`.
#[unsafe(export_name = "reovim_upcall_l3_estack_push")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_estack_push(kind: i32, name: *mut u8, line: i32) {
    // SAFETY: caller guarantees NUL-terminated `name`.
    unsafe {
        let _ = crate::runtime::reovim_estack_push(kind, name, line);
    }
}

/// # Safety
/// Forwards `runtime::reovim_estack_pop` for `reovim-text::spell_file_read`.
#[unsafe(export_name = "reovim_upcall_l3_estack_pop")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_estack_pop() {
    // SAFETY: paired with a prior `reovim_estack_push`.
    unsafe {
        crate::runtime::reovim_estack_pop();
    }
}

/// # Safety
/// Forwards `reovim_spell_file_reading` for `reovim-text::spell_file_read`.
#[unsafe(export_name = "reovim_upcall_l3_spell_file_reading")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_file_reading(
    notopen: bool,
    name: *const u8,
) {
    // SAFETY: caller guarantees NUL-terminated `name`.
    unsafe { crate::spell::retired::reovim_spell_file_reading(notopen, name) }
}

/// # Safety
/// Forwards `(u64)` `message::smsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_smsg_u")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_smsg_u(fmt: *const u8, n: u64) {
    // SAFETY: caller guarantees NUL-terminated format string.
    unsafe {
        crate::message::smsg_fmt(0, fmt, &[crate::message::FormatArg::Unsigned(n)]);
    }
}

/// # Safety
/// Forwards `(u64)` `message::semsg_fmt` for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_semsg_u")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_semsg_u(fmt: *const u8, n: u64) {
    // SAFETY: caller guarantees NUL-terminated format string.
    unsafe {
        crate::message::semsg_fmt(fmt, &[crate::message::FormatArg::Unsigned(n)]);
    }
}

/// # Safety
/// Forwards `verbose_enter` for `reovim-text::spell_sugfile`.
#[unsafe(export_name = "reovim_upcall_l3_verbose_enter")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_verbose_enter() {
    // SAFETY: global message host is live during editor execution.
    unsafe { crate::spell::retired::verbose_enter() }
}

/// # Safety
/// Forwards `verbose_leave` for `reovim-text::spell_sugfile`.
#[unsafe(export_name = "reovim_upcall_l3_verbose_leave")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_verbose_leave() {
    // SAFETY: paired with a prior `verbose_enter`.
    unsafe { crate::spell::retired::verbose_leave() }
}

/// # Safety
/// Forwards `filesystem::reovim_os_path_exists` for `reovim-text::spell_builder`.
#[unsafe(export_name = "reovim_upcall_l3_os_path_exists")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_os_path_exists(path: *const u8) -> bool {
    // SAFETY: caller guarantees NUL-terminated `path`.
    unsafe { crate::filesystem::reovim_os_path_exists(path) }
}

/// # Safety
/// Forwards `filesystem::reovim_os_isdir` for `reovim-text::spell_builder`.
#[unsafe(export_name = "reovim_upcall_l3_os_isdir")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_os_isdir(path: *const u8) -> bool {
    // SAFETY: caller guarantees NUL-terminated `path`.
    unsafe { crate::filesystem::reovim_os_isdir(path) }
}

/// # Safety
/// Forwards `native_paths().fnamecmp` for `reovim-text::spell_sugload`.
#[unsafe(export_name = "reovim_upcall_l3_fnamecmp")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_fnamecmp(a: *const u8, b: *const u8) -> i32 {
    // SAFETY: caller guarantees NUL-terminated paths `a` and `b`.
    unsafe { crate::paths::native_paths().fnamecmp(a, b) }
}

/// # Safety
/// Forwards `reovim_spell_sugfile_line_count` for `reovim-text::spell_sugfile`.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugfile_line_count")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_sugfile_line_count(buf: *mut c_void) -> i32 {
    // SAFETY: caller guarantees `buf` is a live suggestion buffer.
    unsafe { crate::spell::retired::reovim_spell_sugfile_line_count(buf) }
}

/// # Safety
/// Forwards `reovim_spell_sugfile_line` for `reovim-text::spell_sugfile`.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugfile_line")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_sugfile_line(
    buf: *mut c_void,
    lnum: i32,
    len: *mut i32,
) -> *const u8 {
    // SAFETY: caller guarantees `buf` is a live buffer and `len` is writable.
    unsafe { crate::spell::retired::reovim_spell_sugfile_line(buf, lnum, len) }
}

/// # Safety
/// Forwards `reovim_spell_sugfile_show` for `reovim-text::spell_sugfile`.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugfile_show")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_sugfile_show(text: *const u8) {
    // SAFETY: caller guarantees NUL-terminated `text`.
    unsafe { crate::spell::retired::reovim_spell_sugfile_show(text) }
}

/// # Safety
/// Forwards `reovim_spell_builder_conv_none` for `reovim-text::spell_builder`.
#[unsafe(export_name = "reovim_upcall_l3_spell_builder_conv_none")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_builder_conv_none(spin: *mut c_void) {
    // SAFETY: caller guarantees valid `spin`.
    unsafe { crate::spell::retired::reovim_spell_builder_conv_none(spin) }
}

/// # Safety
/// Forwards `reovim_spell_builder_conv_reset` for `reovim-text::spell_builder`.
#[unsafe(export_name = "reovim_upcall_l3_spell_builder_conv_reset")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_builder_conv_reset(spin: *mut c_void) {
    // SAFETY: caller guarantees valid `spin`.
    unsafe { crate::spell::retired::reovim_spell_builder_conv_reset(spin) }
}

/// # Safety
/// Forwards `message::reovim_internal_error` for `reovim-text::spell_suggest_sound`.
#[unsafe(export_name = "reovim_upcall_l3_internal_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_internal_error(msg: *const u8) {
    // SAFETY: caller guarantees NUL-terminated error label `msg`.
    unsafe {
        crate::message::reovim_internal_error(
            msg,
            &raw const crate::message::retired::reovim_message_core_host,
        );
    }
}

/// # Safety
/// Forwards `memline::reovim_ml_get_buf` for `reovim-text::spell_suggest_sound`.
#[unsafe(export_name = "reovim_upcall_l3_ml_get_buf")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_ml_get_buf(
    buf: *mut c_void,
    lnum: i32,
) -> *mut u8 {
    // SAFETY: caller guarantees `buf` is a live buffer and `lnum` is in range.
    unsafe {
        crate::storage::memline::reovim_ml_get_buf(
            buf,
            lnum,
            crate::spell::retired::memline_host() as *const _,
        )
    }
}

/// # Safety
/// Forwards `utf_iscomposing_legacy` for `reovim-text::spell_suggest_walk`.
#[unsafe(export_name = "reovim_upcall_l3_utf_iscomposing")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_utf_iscomposing(c: i32) -> bool {
    // SAFETY: pure Unicode table lookup on codepoint `c`.
    unsafe { crate::value::mbyte::retired::utf_iscomposing_legacy(c) }
}

/// # Safety
/// Forwards `input::os::reovim_os_breakcheck` for `reovim-text::spell_suggest_walk`.
#[unsafe(export_name = "reovim_upcall_l3_os_breakcheck")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_os_breakcheck() {
    // SAFETY: global OS input host is live during editor execution.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck() }
}

/// # Safety
/// Returns the live global `p_sps` pointer for `reovim-text::spell_suggest_drive`.
#[unsafe(export_name = "reovim_upcall_l3_p_sps_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_sps_ptr() -> *mut *mut u8 {
    crate::spell::retired::p_sps_ptr()
}

/// # Safety
/// Forwards `input::buffer::reovim_plain_vgetc` for `reovim-text::spell_suggest_drive`.
#[unsafe(export_name = "reovim_upcall_l3_plain_vgetc")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_plain_vgetc() -> i32 {
    // SAFETY: global input buffer state is live during editor execution.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_plain_vgetc() }
}

/// # Safety
/// Forwards `reovim_spell_sugdrive_expr_each` for `reovim-text::spell_suggest_drive`.
#[unsafe(export_name = "reovim_upcall_l3_spell_sugdrive_expr_each")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_sugdrive_expr_each(
    badword: *mut u8,
    expr: *mut u8,
    visit: unsafe extern "C-unwind" fn(*mut c_void, *const u8, i32),
    ctx: *mut c_void,
) {
    // SAFETY: caller guarantees valid NUL-terminated strings, callback, and context pointer.
    unsafe { crate::spell::retired::reovim_spell_sugdrive_expr_each(badword, expr, visit, ctx) }
}

/// # Safety
/// Returns the live global `p_msm` pointer for `reovim-text::spell_commands`.
#[unsafe(export_name = "reovim_upcall_l3_p_msm_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_msm_ptr() -> *mut *mut u8 {
    crate::spell::retired::p_msm_ptr()
}

/// # Safety
/// Forwards the L6 screen `redraw_all_later` upcall for `reovim-text`.
#[unsafe(export_name = "reovim_upcall_l3_redraw_all_later")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_redraw_all_later(kind: i32) {
    // SAFETY: forwards to the L6 screen upcall; the screen host is live during editor execution.
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(kind) }
}

/// # Safety
/// Forwards `native_paths().free_wild` for `reovim-text::spell_commands`.
#[unsafe(export_name = "reovim_upcall_l3_free_wild")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_free_wild(count: i32, files: *mut *mut u8) {
    // SAFETY: caller guarantees `files` came from `get_arglist_exp`.
    unsafe { crate::paths::native_paths().free_wild(count, files) }
}

/// # Safety
/// Forwards `paths::is_pathsep` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_is_pathsep")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_is_pathsep(c: i32) -> bool {
    crate::paths::is_pathsep(c)
}

/// # Safety
/// Forwards `environment::reovim_get_xdg_home` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_get_xdg_home")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_get_xdg_home(kind: i32) -> *mut u8 {
    // SAFETY: XDG home query returns an allocated NUL-terminated path or null.
    unsafe { crate::environment::reovim_get_xdg_home(kind as usize) }
}

/// # Safety
/// Forwards `filesystem::operations::reovim_os_mkdir_recurse` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_os_mkdir_recurse")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_os_mkdir_recurse(
    path: *const u8,
    mode: i32,
    failed: *mut *mut u8,
) -> i32 {
    // SAFETY: caller guarantees NUL-terminated `path` and writable `failed`.
    unsafe {
        crate::filesystem::operations::reovim_os_mkdir_recurse(
            path,
            mode,
            failed,
            core::ptr::null_mut(),
            crate::paths::native_paths().separator_byte(),
        )
    }
}

/// # Safety
/// Forwards `filesystem::tempdir::tempname` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_tempname")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_tempname() -> *mut u8 {
    // SAFETY: tempname allocates a fresh NUL-terminated path or null.
    unsafe { crate::filesystem::tempdir::tempname() }
}

/// # Safety
/// Forwards `native_paths().directory_exists` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_directory_exists")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_directory_exists(path: *const u8) -> bool {
    // SAFETY: caller guarantees NUL-terminated `path`.
    unsafe { crate::paths::native_paths().directory_exists(path.cast_mut()) }
}

/// # Safety
/// Forwards `paths::path_tail_with_sep` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_path_tail_with_sep")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_path_tail_with_sep(fname: *mut u8) -> *mut u8 {
    // SAFETY: caller guarantees NUL-terminated `fname`.
    unsafe { crate::paths::path_tail_with_sep(fname) }
}

/// # Safety
/// Forwards `reovim_spell_command_arglist` for `reovim-text::spell_commands`.
#[unsafe(export_name = "reovim_upcall_l3_spell_command_arglist")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_command_arglist(
    arg: *mut u8,
    fcount: *mut i32,
    fnames: *mut *mut *mut u8,
) -> bool {
    // SAFETY: caller guarantees NUL-terminated `arg` and writable out-pointers.
    unsafe { crate::spell::retired::reovim_spell_command_arglist(arg, fcount, fnames) }
}

/// # Safety
/// Forwards `reovim_spell_wordlist_message` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_message")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordlist_message(
    kind: i32,
    fname: *const u8,
    word: *const u8,
    len: i32,
    n: i32,
) {
    // SAFETY: caller guarantees valid message kind and NUL-terminated strings when non-null.
    unsafe { crate::spell::retired::reovim_spell_wordlist_message(kind, fname, word, len, n) }
}

/// # Safety
/// Forwards `reovim_spell_wordlist_find_buffer` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_find_buffer")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordlist_find_buffer(
    fname: *mut u8,
) -> *mut c_void {
    // SAFETY: caller guarantees NUL-terminated `fname`.
    unsafe { crate::spell::retired::reovim_spell_wordlist_find_buffer(fname) }
}

/// # Safety
/// Forwards `reovim_spell_wordlist_changed` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_changed")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordlist_changed(buf: *mut c_void) -> bool {
    // SAFETY: caller guarantees `buf` is a live buffer pointer.
    unsafe { crate::spell::retired::reovim_spell_wordlist_changed(buf) }
}

/// # Safety
/// Forwards `reovim_spell_wordlist_reload` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_reload")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordlist_reload(buf: *mut c_void) {
    // SAFETY: caller guarantees `buf` is a live buffer pointer.
    unsafe { crate::spell::retired::reovim_spell_wordlist_reload(buf) }
}

/// # Safety
/// Forwards `reovim_spell_wordlist_set` for `reovim-text::spell_wordlist`.
#[unsafe(export_name = "reovim_upcall_l3_spell_wordlist_set")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_spell_wordlist_set(name: *const u8) {
    // SAFETY: caller guarantees NUL-terminated `name`.
    unsafe { crate::spell::retired::reovim_spell_wordlist_set(name) }
}

/// # Safety
/// Forwards `environment::reovim_expand_env` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_expand_env")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_expand_env(
    src: *const u8,
    dst: *mut u8,
    dstlen: i32,
) {
    // SAFETY: caller guarantees NUL-terminated `src` and writable `dst` of `dstlen` bytes.
    unsafe {
        crate::environment::reovim_expand_env(src, dst, dstlen);
    }
}

/// # Safety
/// Compares two paths by `os_fileinfo` on non-Unix platforms for `reovim-text::spell_language`.
#[cfg(not(unix))]
#[unsafe(export_name = "reovim_upcall_l3_same_file_nonunix")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_same_file_nonunix(
    a: *const u8,
    b: *const u8,
) -> bool {
    // SAFETY: caller guarantees NUL-terminated paths `a` and `b`.
    unsafe {
        let mut sa = crate::filesystem::Stat::default();
        let mut sb = crate::filesystem::Stat::default();
        if !crate::filesystem::reovim_os_fileinfo(a, &mut sa)
            || !crate::filesystem::reovim_os_fileinfo(b, &mut sb)
        {
            return false;
        }
        let a_words = (&raw const sa).cast::<u64>();
        let b_words = (&raw const sb).cast::<u64>();
        *a_words == *b_words && *a_words.add(6) == *b_words.add(6)
    }
}

/// # Safety
/// Forwards `runtime::reovim_do_in_runtimepath` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_do_in_runtimepath")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_do_in_runtimepath(
    name: *const u8,
    flags: i32,
    cb: unsafe extern "C" fn(i32, *mut *mut u8, bool, *mut c_void) -> bool,
    cookie: *mut c_void,
) -> i32 {
    // SAFETY: caller guarantees NUL-terminated `name` and valid callback/cookie.
    unsafe { crate::runtime::reovim_do_in_runtimepath(name.cast_mut(), flags, cb, cookie) }
}

/// # Safety
/// Dispatches `EVENT_SPELLFILEMISSING` autocmd for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_autocmd_spellfilemissing")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_autocmd_spellfilemissing(
    lang: *mut u8,
    fname: *mut u8,
    buf: *mut c_void,
) -> bool {
    // SAFETY: caller guarantees NUL-terminated `lang`, `fname`, and live `buf`.
    unsafe {
        crate::autocmd::dispatch::reovim_autocmd_apply(
            crate::spell::retired::EVENT_SPELLFILEMISSING,
            lang,
            fname,
            false,
            buf,
            &raw const crate::autocmd::retired::reovim_autocmd_dispatch_host,
        )
    }
}

/// # Safety
/// Reads `*starting_ptr()` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_starting_val")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_starting_val() -> i32 {
    // SAFETY: `starting` is a static global `i32`.
    unsafe { *crate::spell::retired::starting_ptr() }
}

/// # Safety
/// Initializes a `storage::buffer::Reference` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_bufref_init")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_bufref_init(
    bufref: *mut c_void,
    buf: *mut c_void,
) {
    // SAFETY: caller guarantees `bufref` points to a valid `storage::buffer::Reference`.
    unsafe {
        crate::storage::buffer::reovim_buffer_reference(
            bufref.cast::<crate::storage::buffer::Reference>(),
            buf,
            crate::spell::retired::storage_buffer_host(),
        );
    }
}

/// # Safety
/// Checks both `reovim_bufref_valid` and `reovim_win_valid_any_tab` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_bufref_and_win_valid")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_bufref_and_win_valid(
    bufref: *mut c_void,
    w: *mut c_void,
) -> bool {
    // SAFETY: caller guarantees `bufref` points to an initialized `Reference`.
    unsafe {
        let wh = crate::spell::retired::window_host() as *const _;
        crate::value::window::reovim_bufref_valid(bufref.cast(), wh)
            && crate::value::window::reovim_win_valid_any_tab(w, wh)
    }
}

/// # Safety
/// Forwards `reovim_upcall_l6s_redraw_later` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_redraw_later")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_redraw_later(w: *mut c_void, kind: i32) {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w, kind);
    }
}

/// # Safety
/// Executes `*prog` against `input` and returns whether match end equals `endpoint`, updating `*prog`.
#[unsafe(export_name = "reovim_upcall_l3_regex_exec_end")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_exec_end(
    prog: *mut *mut reovim_text::regex_types::Prog,
    input: *mut u8,
    endpoint: *mut u8,
) -> bool {
    // SAFETY: caller guarantees valid `prog` slot and NUL-terminated `input`.
    unsafe {
        let mut matched: crate::regex::Match = core::mem::zeroed();
        matched.prog = (*prog).cast();
        let hit = crate::regex::boundaries::reovim_regex_exec(
            &mut matched,
            input,
            0,
            &raw const crate::regex::reovim_regex_boundary_host,
        ) && matched.end[0] == endpoint;
        *prog = matched.prog.cast();
        hit
    }
}

/// # Safety
/// Forwards `memline::reovim_ml_get_length` for `reovim-text::spell_navigation`.
#[unsafe(export_name = "reovim_upcall_l3_ml_get_length")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_ml_get_length(buf: *mut c_void, lnum: i32) -> i32 {
    // SAFETY: caller guarantees `buf` is a live buffer pointer and `lnum` is a valid 1-based line.
    unsafe {
        crate::storage::memline::reovim_ml_get_length(
            buf,
            lnum,
            crate::spell::retired::memline_host() as *const _,
        )
    }
}

/// # Safety
/// Reads `*p_ws_ptr()` for `reovim-text::spell_navigation`.
#[unsafe(export_name = "reovim_upcall_l3_p_ws_val")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_ws_val() -> i32 {
    // SAFETY: `p_ws` is a static global `i32`.
    unsafe { *crate::spell::retired::p_ws_ptr() }
}

/// # Safety
/// Emits the wrap-around navigation warning unless `shortmess` contains `'s'`.
#[unsafe(export_name = "reovim_upcall_l3_nav_wrap_warn")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_nav_wrap_warn(backwards: bool) {
    // SAFETY: uses global option host and navigation warning handler.
    unsafe {
        if !crate::options::reovim_shortmess(
            b's'.into(),
            crate::spell::retired::option_host() as *const _,
        ) {
            crate::spell::retired::reovim_spell_navigation_warning(backwards);
        }
    }
}

/// # Safety
/// Forwards `reovim_spell_sugcommand_message` for `reovim-text::spell_suggest_command`.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_message")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_message(
    kind: i32,
    len: i32,
    ptr: *const u8,
) {
    // SAFETY: caller upholds `reovim_spell_sugcommand_message`'s pointer contract.
    unsafe { crate::spell::retired::reovim_spell_sugcommand_message(kind, len, ptr) }
}

/// # Safety
/// Starts the `z=` suggestion list display and returns whether `'rightleft'` is active.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_choose_begin")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_choose_begin(
    badlen: i32,
    badptr: *const u8,
) -> bool {
    // SAFETY: accesses live `curwin` and `reovim_message_core_host`.
    unsafe {
        let msg = &crate::message::retired::reovim_message_core_host;
        let rl = *(*crate::spell::retired::curwin_ptr())
            .cast::<u8>()
            .add(crate::options::RIGHTLEFT_WINDOW)
            .cast::<i32>()
            != 0;
        *msg.command_rightleft().cast_mut() = rl;
        crate::message::reovim_msg_start(msg);
        *msg.message_row() = *msg.rows() - 1;
        *msg.lines_left() = *msg.rows();
        crate::spell::retired::reovim_spell_sugcommand_message(4, badlen, badptr);
        crate::message::reovim_msg_clr_eos(msg);
        crate::message::reovim_msg_putchar(i32::from(b'\n'), msg);
        *msg.scroll() = 1;
        rl
    }
}

/// # Safety
/// Outputs a NUL-terminated message string via `reovim_msg_puts`.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_msg_puts")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_msg_puts(s: *const u8) {
    // SAFETY: caller guarantees NUL-terminated `s`.
    unsafe {
        crate::message::reovim_msg_puts(s, &crate::message::retired::reovim_message_core_host);
    }
}

/// # Safety
/// Advances message column via `reovim_msg_advance`.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_msg_advance")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_msg_advance(col: i32) {
    // SAFETY: uses global message host.
    unsafe {
        crate::message::reovim_msg_advance(col, &crate::message::retired::reovim_message_core_host);
    }
}

/// # Safety
/// Emits a newline in the `z=` list unless UI ext_messages omits the trailing newline.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_msg_newline")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_msg_newline(is_last: bool) {
    // SAFETY: uses global message host and L6 UI upcall.
    unsafe {
        let msg = &crate::message::retired::reovim_message_core_host;
        if !crate::upcalls_l6_ui::reovim_upcall_l6u_has(4_usize as i32) || !is_last {
            crate::message::reovim_msg_putchar(i32::from(b'\n'), msg);
        }
    }
}

/// # Safety
/// Prompts the user to pick a suggestion number and restores message scroll state.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_choose_prompt")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_choose_prompt(
    count: i32,
    msg_scroll_save: i32,
) -> i32 {
    // SAFETY: uses global prompt upcall and message host.
    unsafe {
        let msg = &crate::message::retired::reovim_message_core_host;
        let mut mouse_used = false;
        *msg.command_rightleft().cast_mut() = false;
        *msg.column() = 0;
        let mut selected = crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
            core::ptr::null_mut(),
            0,
            false,
            &raw mut mouse_used,
        );
        if mouse_used {
            selected = count + 1
                - (*(&raw mut crate::startup::globals_retired::cmdline_row).cast::<i32>()
                    - *(&raw const crate::startup::globals_retired::mouse_row).cast::<i32>());
        }
        *msg.lines_left() = *msg.rows();
        *msg.scroll() = msg_scroll_save;
        selected
    }
}

/// # Safety
/// Reads `(scroll, rows, verbose_level)` from the global message host.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_msg_state")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_msg_state(
    scroll_out: *mut i32,
    rows_out: *mut i32,
    verbose_out: *mut i32,
) {
    // SAFETY: caller provides writable non-null out pointers.
    unsafe {
        let msg = &crate::message::retired::reovim_message_core_host;
        *scroll_out = *msg.scroll();
        *rows_out = *msg.rows();
        *verbose_out = *msg.verbose_level() as i32;
    }
}

/// # Safety
/// Sets ext_messages kind to `"confirm"`.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_set_confirm_kind")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_set_confirm_kind() {
    // SAFETY: uses global message host with static C string.
    unsafe {
        crate::message::reovim_msg_ext_set_kind(
            c"confirm".as_ptr().cast(),
            &crate::message::retired::reovim_message_core_host,
        );
    }
}

/// # Safety
/// Handles active visual selection for `z=`: returns 0 if inactive, 1 if valid, -1 if multiline.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_visual_select")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_visual_select(
    cursor_lnum: i32,
    cursor_col: *mut i32,
    badlen_out: *mut i32,
) -> i32 {
    // SAFETY: caller provides writable `cursor_col` and `badlen_out`.
    unsafe {
        if !*(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>() {
            return 0;
        }
        let msg = &crate::message::retired::reovim_message_core_host;
        let visual = *(&raw const crate::startup::globals_retired::VIsual)
            .cast::<reovim_text::spell_suggest_command::Pos>();
        if cursor_lnum != visual.lnum {
            crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(msg.shell_bell() << 1);
            return -1;
        }
        let mut badlen = *cursor_col - visual.col;
        if badlen < 0 {
            badlen = -badlen;
        } else {
            *cursor_col = visual.col;
        }
        badlen += 1;
        (crate::upcalls_l5_input::reovim_upcall_l5i_nm_end_visual_mode)();
        badlen = badlen
            .min((crate::upcalls_l5_input::reovim_upcall_l5i_nm_cursor_line_len)() - *cursor_col);
        *badlen_out = badlen;
        1
    }
}

/// # Safety
/// Returns the current cursor line pointer and writes its length into `len_out` if non-null.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_cursor_line")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_cursor_line(
    len_out: *mut usize,
) -> *const u8 {
    // SAFETY: L5 input upcalls read the active cursor line.
    unsafe {
        if !len_out.is_null() {
            *len_out = (crate::upcalls_l5_input::reovim_upcall_l5i_nm_cursor_line_len)() as usize;
        }
        (crate::upcalls_l5_input::reovim_upcall_l5i_nm_cursor_line_ptr)().cast::<u8>()
    }
}

/// # Safety
/// Calls `beep_flush` for `reovim-text::spell_suggest_command`.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_beep_flush")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_beep_flush() {
    // SAFETY: calls L5 input `beep_flush` upcall.
    unsafe {
        (crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush)();
    }
}

/// # Safety
/// Saves undo state at cursor and returns whether `u_save_cursor` succeeded (`OK == 1`).
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_undo_save_cursor")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_undo_save_cursor() -> bool {
    // SAFETY: calls global `reovim_undo_save_cursor`.
    unsafe {
        crate::storage::undo::reovim_undo_save_cursor(
            &raw const crate::storage::undo::retired::reovim_storage_undo_host,
        ) == 1
    }
}

/// # Safety
/// Updates redo buffer, replaces current line `lnum` with `new_line`, and notifies change tracking.
#[unsafe(export_name = "reovim_upcall_l3_sugcmd_apply_replace")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_sugcmd_apply_replace(
    lnum: i32,
    new_line: *mut u8,
    col: i32,
    redo_len: i32,
    orglen: i32,
    wordlen: i32,
) {
    // SAFETY: caller transfers ownership of `new_line` to `ml_replace_current`.
    unsafe {
        crate::upcalls_l5_input::reovim_upcall_l5i_buf_reset_redobuff();
        crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff(c"ciw".as_ptr().cast());
        crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_redobuff_lit(
            new_line.add(col as usize),
            redo_len,
        );
        crate::upcalls_l5_input::reovim_upcall_l5i_buf_append_char_redobuff(27);
        let ch = &raw const crate::storage::change::retired::reovim_storage_change_host;
        crate::storage::memline::reovim_ml_replace_current(lnum, new_line, false, (*ch).memline());
        crate::storage::change::reovim_change_inserted(lnum, col, orglen, wordlen, ch);
    }
}

/// # Safety
/// Formats `msg` with `arg` via `snprintf` and reports via `reovim_semsg`.
#[unsafe(export_name = "reovim_upcall_l3_regex_message_arg")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_message_arg(msg: *const u8, arg: *const u8) {
    // SAFETY: caller guarantees NUL-terminated `msg` format and `arg`.
    unsafe {
        let mh = &raw const crate::decoration_provider::reovim_message_core_host;
        crate::ffi::libc_ext::snprintf((*mh).error_buffer(), (*mh).io_capacity(), msg, arg);
        crate::message::reovim_semsg(mh);
    }
}

/// # Safety
/// Forwards `reovim_iemsg` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_iemsg")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_iemsg(msg: *const u8) {
    // SAFETY: caller guarantees NUL-terminated `msg`.
    unsafe {
        crate::message::reovim_iemsg(
            msg,
            &raw const crate::decoration_provider::reovim_message_core_host,
        );
    }
}

/// # Safety
/// Forwards `mbyte::isprintc_direct` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_isprintc")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_isprintc(c: i32) -> bool {
    // SAFETY: pure codepoint printability lookup.
    unsafe { crate::value::mbyte::isprintc_direct(c) }
}

/// # Safety
/// Forwards `mbyte::reovim_mb_tolower` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_mb_tolower")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_mb_tolower(c: i32) -> i32 {
    // SAFETY: pure codepoint lowercase conversion.
    unsafe {
        crate::value::mbyte::reovim_mb_tolower(
            c,
            &raw const crate::value::mbyte::retired::reovim_mbyte_host,
        )
    }
}

/// # Safety
/// Returns `&raw const globals_retired::p_cpo` for `reovim-text::regex_engine::boundaries`.
#[unsafe(export_name = "reovim_upcall_l3_regex_p_cpo_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_p_cpo_ptr() -> *const *mut u8 {
    (&raw const crate::startup::globals_retired::p_cpo).cast()
}

/// # Safety
/// Resolves mark `name` in `(buf, win)` into `(line_out, col_out)`.
#[unsafe(export_name = "reovim_upcall_l3_regex_mark_position")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_mark_position(
    buf: *mut c_void,
    win: *mut c_void,
    name: i32,
    line_out: *mut i32,
    col_out: *mut i32,
) -> bool {
    // SAFETY: caller guarantees writable `line_out`/`col_out` and live `buf`/`win`.
    unsafe {
        let fm = crate::upcalls_l5_edit::reovim_upcall_l5e_m_get(
            buf,
            win,
            core::ptr::null_mut(),
            0,
            name,
        );
        if fm.is_null() {
            return false;
        }
        *line_out = (*fm).position.line;
        *col_out = (*fm).position.col;
        true
    }
}

/// # Safety
/// Returns `&raw const globals_retired::VIsual`.
#[unsafe(export_name = "reovim_upcall_l3_regex_visual_pos_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_visual_pos_ptr() -> *const c_void {
    (&raw const crate::startup::globals_retired::VIsual).cast()
}

/// # Safety
/// Returns `&raw const globals_retired::VIsual_active`.
#[unsafe(export_name = "reovim_upcall_l3_regex_visual_active_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_visual_active_ptr() -> *const bool {
    (&raw const crate::startup::globals_retired::VIsual_active).cast()
}

/// # Safety
/// Returns `&raw const globals_retired::VIsual_mode`.
#[unsafe(export_name = "reovim_upcall_l3_regex_visual_mode_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_visual_mode_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::VIsual_mode).cast()
}

/// # Safety
/// Returns `&raw const globals_retired::p_sel`.
#[unsafe(export_name = "reovim_upcall_l3_regex_p_sel_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_p_sel_ptr() -> *const *mut u8 {
    (&raw const crate::startup::globals_retired::p_sel).cast()
}

/// # Safety
/// Returns `&raw const globals_retired::called_emsg`.
#[unsafe(export_name = "reovim_upcall_l3_regex_called_emsg_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_called_emsg_ptr() -> *const i32 {
    (&raw const crate::startup::globals_retired::called_emsg).cast()
}

/// # Safety
/// Forwards `MbyteHost::arabic_shaping()`.
#[unsafe(export_name = "reovim_upcall_l3_regex_arabic_shaping")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_arabic_shaping() -> bool {
    crate::value::mbyte::MbyteHost::arabic_shaping()
}

/// # Safety
/// Forwards `reovim_input_unicode_property` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_input_unicode_property")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_input_unicode_property(c: i32) -> u32 {
    // SAFETY: pure Unicode codepoint property lookup.
    unsafe { crate::value::mbyte::retired::reovim_input_unicode_property(c) }
}

/// # Safety
/// Forwards `reovim_tv_list_alloc` and increments `refs` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_tv_list_alloc")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_tv_list_alloc(len: i64) -> *mut c_void {
    // SAFETY: allocates a VimScript list via `reovim_value_host` and bumps its refcount.
    unsafe {
        let list = crate::value::reovim_tv_list_alloc(
            &raw const crate::value::typval_retired::reovim_value_host,
            len as isize,
        );
        if !list.is_null() {
            (*list).refs += 1;
        }
        list.cast()
    }
}

/// # Safety
/// Forwards `reovim_tv_list_append_string` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_tv_list_append_string")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_tv_list_append_string(
    list: *mut c_void,
    s: *const u8,
    len: isize,
) {
    // SAFETY: caller guarantees `list` came from `tv_list_alloc` and `s` is valid.
    unsafe {
        crate::value::reovim_tv_list_append_string(
            &raw const crate::value::typval_retired::reovim_value_host,
            list.cast(),
            s,
            len,
        );
    }
}

/// # Safety
/// Returns the `'regexpengine'` option variable pointer.
#[unsafe(export_name = "reovim_upcall_l3_regex_option_engine_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_option_engine_ptr() -> *mut i64 {
    // SAFETY: caches the static option variable address for `'regexpengine'`.
    unsafe {
        static mut CACHED: *mut i64 = core::ptr::null_mut();
        if CACHED.is_null() {
            let idx = crate::options::lookup::reovim_find_option(c"regexpengine".as_ptr().cast());
            let opt = crate::options::retired::get_option(idx);
            CACHED = *opt
                .cast::<u8>()
                .add(crate::options::OPTION_VAR)
                .cast::<*mut i64>();
        }
        CACHED
    }
}

/// # Safety
/// Reads the `'maxmempattern'` option value.
#[unsafe(export_name = "reovim_upcall_l3_regex_maxmem")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_maxmem() -> i64 {
    // SAFETY: caches the static option variable address for `'maxmempattern'`.
    unsafe {
        static mut CACHED: *const i64 = core::ptr::null();
        if CACHED.is_null() {
            let idx = crate::options::lookup::reovim_find_option(c"maxmempattern".as_ptr().cast());
            let opt = crate::options::retired::get_option(idx);
            CACHED = *opt
                .cast::<u8>()
                .add(crate::options::OPTION_VAR)
                .cast::<*const i64>();
        }
        *CACHED
    }
}

/// # Safety
/// Forwards `memline::native::ml_get_buf_len` for `reovim-text::regex_engine`.
#[unsafe(export_name = "reovim_upcall_l3_regex_line_len")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_line_len(
    buf: *mut c_void,
    lnum: i32,
) -> i32 {
    // SAFETY: caller guarantees live `buf` and valid 1-based `lnum`.
    unsafe { crate::storage::memline::native::ml_get_buf_len(buf, lnum) }
}

/// # Safety
/// Reports E877 invalid character class error via `reovim_siemsg`.
#[unsafe(export_name = "reovim_upcall_l3_regex_class_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_class_error(c: i64) {
    // SAFETY: formats into global error buffer and calls `reovim_siemsg`.
    unsafe {
        let mh = &raw const crate::decoration_provider::reovim_message_core_host;
        crate::ffi::libc_ext::snprintf(
            (*mh).error_buffer(),
            (*mh).io_capacity(),
            c"E877: (NFA regexp) Invalid character class: %lld"
                .as_ptr()
                .cast(),
            c,
        );
        crate::message::reovim_siemsg(mh);
    }
}

/// # Safety
/// Computes virtual column width at `(win, line, text, col)` via L5 cursor upcalls.
#[unsafe(export_name = "reovim_upcall_l3_regex_virtual_width")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_virtual_width(
    win: *mut c_void,
    line: i32,
    text: *const u8,
    col: i32,
) -> i32 {
    // SAFETY: `csarg` is stack-allocated `CharacterSizeContext` passed to L5 cursor upcalls.
    unsafe {
        let mut csarg: crate::decoration::CharacterSizeContext = core::mem::zeroed();
        let cstype = crate::upcalls_l5_cursor::reovim_upcall_l5c_init_charsize_arg(
            (&raw mut csarg).cast(),
            win,
            line,
            text.cast_mut(),
        );
        if cstype == 1 {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_linesize_fast(
                (&raw const csarg).cast(),
                0,
                col,
            )
        } else {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_linesize_regular(
                (&raw mut csarg).cast(),
                0,
                col,
            )
        }
    }
}

/// # Safety
/// Reports regex compiler/engine errors (`kind` 0..=17).
#[unsafe(export_name = "reovim_upcall_l3_regex_bt_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_bt_error(kind: i32, magic: bool, c: i32) {
    let slash: *const u8 = if magic {
        c"".as_ptr().cast()
    } else {
        c"\\".as_ptr().cast()
    };
    // SAFETY: formats into global error buffer and reports via `reovim_semsg`/`reovim_iemsg`.
    unsafe {
        let mh = &raw const crate::decoration_provider::reovim_message_core_host;
        let buf = (*mh).error_buffer();
        let cap = (*mh).io_capacity();
        match kind {
            0 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E59: Invalid character after %s@".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            1 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E60: Too many complex %s{...}s".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            2 => {
                crate::ffi::libc_ext::snprintf(buf, cap, c"E61: Nested %s*".as_ptr().cast(), slash);
                crate::message::reovim_semsg(mh);
            }
            3 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E62: Nested %s%c".as_ptr().cast(),
                    slash,
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            4 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E51: Too many %s(".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            5 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E53: Unmatched %s%%(".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            6 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E54: Unmatched %s(".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            7 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E55: Unmatched %s)".as_ptr().cast(),
                    slash,
                );
                crate::message::reovim_semsg(mh);
            }
            8 => {
                crate::message::reovim_iemsg(c"E38: Null argument".as_ptr().cast(), mh);
            }
            9 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E869: (NFA) Unknown operator '\\@%c'".as_ptr().cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            10 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E1281: Atom '\\%%#=%c' must be at the start of the pattern"
                        .as_ptr()
                        .cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            11 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E1204: No Number allowed after .: '\\%%%c'"
                        .as_ptr()
                        .cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            12 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E64: %s%c follows nothing".as_ptr().cast(),
                    slash,
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            13 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E877: (NFA regexp) Invalid character class: %lld"
                        .as_ptr()
                        .cast(),
                    i64::from(c),
                );
                crate::message::reovim_semsg(mh);
            }
            14 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E866: (NFA regexp) Misplaced %c".as_ptr().cast(),
                    c as i8 as i32,
                );
                crate::message::reovim_semsg(mh);
            }
            15 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E867: (NFA) Unknown operator '\\z%c'".as_ptr().cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            16 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E1273: (NFA regexp) missing value in '\\%%%c'"
                        .as_ptr()
                        .cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            17 => {
                crate::ffi::libc_ext::snprintf(
                    buf,
                    cap,
                    c"E867: (NFA) Unknown operator '\\%%%c'".as_ptr().cast(),
                    c,
                );
                crate::message::reovim_semsg(mh);
            }
            _ => {}
        }
    }
}

/// # Safety
/// Reports regex substitute errors (`kind` 0..=3).
#[unsafe(export_name = "reovim_upcall_l3_regex_sub_error")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_regex_sub_error(kind: i32) {
    // SAFETY: uses process-lifetime `reovim_message_core_host`.
    unsafe {
        let mh = &raw const crate::decoration_provider::reovim_message_core_host;
        match kind {
            0 => {
                crate::message::reovim_emsg(c"E38: Null argument".as_ptr().cast(), mh);
            }
            1 => {
                crate::message::reovim_emsg(
                    c"E1290: substitute nesting too deep".as_ptr().cast(),
                    mh,
                );
            }
            2 => crate::message::reovim_iemsg(
                c"vim_regsub_both(): not enough space".as_ptr().cast(),
                mh,
            ),
            3 => crate::message::reovim_iemsg(c"E43: Damaged match string".as_ptr().cast(), mh),
            _ => {}
        }
    }
}

/// Returns mutable pointer to `IObuff` for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_iobuff_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_iobuff_ptr() -> *mut u8 {
    crate::spell::retired::iobuff_ptr()
}

/// Returns global `p_ic` flag for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_p_ic_val")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_p_ic_val() -> i32 {
    // SAFETY: `p_ic` is a process-global i32 option flag.
    unsafe { *(&raw const crate::startup::globals_retired::p_ic).cast::<i32>() }
}

/// Returns mutable pointer to `p_ws` for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_p_ws_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_p_ws_ptr() -> *mut i32 {
    crate::spell::retired::p_ws_ptr()
}

/// Returns mutable pointer to `sub_nsubs` for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_sub_nsubs_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_sub_nsubs_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::sub_nsubs).cast::<i32>()
}

/// Returns mutable pointer to `sub_nlines` for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_sub_nlines_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_sub_nlines_ptr() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::sub_nlines).cast::<i32>()
}

/// Appends a line to the current buffer for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_ml_append_current")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_ml_append_current(n: i32, p: *mut u8) {
    // SAFETY: Caller passes valid line number and NUL-terminated line buffer.
    unsafe {
        crate::storage::memline::reovim_ml_append_current(
            n,
            p,
            0,
            0,
            crate::spell::retired::memline_host() as *const _,
        );
    }
}

/// Deletes a line in the current buffer for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_ml_delete_current")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_ml_delete_current(n: i32) {
    // SAFETY: Caller passes valid 1-based line number in current buffer.
    unsafe {
        crate::storage::memline::reovim_ml_delete_current(
            n,
            0,
            crate::spell::retired::memline_host() as *const _,
        );
    }
}

/// Replaces a line in the current buffer for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_ml_replace_current")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_ml_replace_current(
    lnum: i32,
    line: *mut u8,
    copy: bool,
) {
    // SAFETY: Caller passes valid line number and heap-allocated line buffer.
    unsafe {
        crate::storage::memline::reovim_ml_replace_current(
            lnum,
            line,
            copy,
            crate::spell::retired::memline_host() as *const _,
        );
    }
}

/// Notifies change tracking after spell replacement for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_change_inserted")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_change_inserted(
    lnum: i32,
    col: i32,
    old_len: i32,
    new_len: i32,
) {
    // SAFETY: Caller passes valid buffer coordinates and byte lengths.
    unsafe {
        crate::storage::change::reovim_change_inserted(
            lnum,
            col,
            old_len,
            new_len,
            &raw const crate::storage::change::retired::reovim_storage_change_host,
        );
    }
}

/// Runs `do_search` for `:spellrepall` in `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_do_search")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_do_search(
    pattern: *const u8,
    len: usize,
) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated search pattern and byte length.
    unsafe {
        crate::search::patterns::reovim_do_search(
            core::ptr::null_mut(),
            47,
            47,
            pattern.cast_mut(),
            len,
            1,
            0x400,
            core::ptr::null_mut(),
            &raw const crate::search::patterns::retired::reovim_search_host,
        )
    }
}

/// Starts a `list_cmd` message output block for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_msg_start_list")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_msg_start_list() {
    // SAFETY: `reovim_message_core_host` is a static immutable host descriptor.
    unsafe {
        crate::message::reovim_msg_ext_set_kind(
            c"list_cmd".as_ptr().cast(),
            &raw const crate::decoration_provider::reovim_message_core_host,
        );
        crate::message::reovim_msg_start(
            &raw const crate::decoration_provider::reovim_message_core_host,
        );
    }
}

/// Emits a single character via `msg_putchar` for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_msg_putchar")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_msg_putchar(c: i32) {
    // SAFETY: `reovim_message_core_host` is a static immutable host descriptor.
    unsafe {
        crate::message::reovim_msg_putchar(
            c,
            &raw const crate::decoration_provider::reovim_message_core_host,
        );
    }
}

/// Ends a message output block for `reovim-text::spell_output`.
#[unsafe(export_name = "reovim_upcall_l3_out_msg_end")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_msg_end() {
    // SAFETY: `reovim_message_core_host` is a static immutable host descriptor.
    unsafe {
        crate::message::reovim_msg_end(
            &raw const crate::decoration_provider::reovim_message_core_host,
        );
    }
}

/// Opens a new window with copied `'spelllang'` and `'spell'` enabled for `:spelldump`,
/// returning `true` when the new buffer is empty and ready for dumping.
#[unsafe(export_name = "reovim_upcall_l3_out_ex_dump_open_new_buf")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_out_ex_dump_open_new_buf() -> bool {
    const OPT_SPELL: i32 = 283;
    const OPT_SPELLLANG: i32 = 286;
    // SAFETY: Mirrors the original `spell::output::ex_dump` option and buffer setup.
    unsafe {
        let opts = crate::spell::retired::option_host() as *const _;
        let language = crate::options::reovim_get_option_value(OPT_SPELLLANG, 2, opts);
        crate::upcalls_l4_eval::reovim_upcall_l4e_do_cmdline_cmd(c"new".as_ptr().cast());
        crate::options::reovim_set_option_value_give_err(
            OPT_SPELL,
            crate::options::OptionValue {
                kind: 0,
                data: crate::options::OptionData { boolean: 1 },
            },
            2,
            opts,
        );
        crate::options::reovim_set_option_value_give_err(OPT_SPELLLANG, language, 2, opts);
        crate::options::reovim_optval_free(language, opts);
        let buf = *crate::spell::retired::curbuf_ptr();
        crate::storage::buffer::reovim_buffer_empty(
            buf,
            crate::spell::retired::storage_buffer_host(),
        )
    }
}
