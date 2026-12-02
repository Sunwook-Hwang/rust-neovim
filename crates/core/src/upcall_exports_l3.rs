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
/// Forwards `profile::reovim_profile_setlimit` with `os_time::reovim_os_hrtime`.
#[unsafe(export_name = "reovim_upcall_l3_profile_setlimit")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_profile_setlimit(msec: i64) -> u64 {
    // SAFETY: `reovim_os_hrtime` is a pure monotonic timer callback.
    unsafe { crate::profile::reovim_profile_setlimit(msec, crate::os_time::reovim_os_hrtime) }
}

/// # Safety
/// Forwards `profile::reovim_profile_passed_limit` with `os_time::reovim_os_hrtime`.
#[unsafe(export_name = "reovim_upcall_l3_profile_passed_limit")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_profile_passed_limit(tm: u64) -> bool {
    // SAFETY: `reovim_os_hrtime` is a pure monotonic timer callback.
    unsafe { crate::profile::reovim_profile_passed_limit(tm, crate::os_time::reovim_os_hrtime) }
}

/// # Safety
/// Returns the live global `p_sps` pointer for `reovim-text::spell_suggest_drive`.
#[unsafe(export_name = "reovim_upcall_l3_p_sps_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_p_sps_ptr() -> *mut *mut u8 {
    crate::spell::retired::p_sps_ptr()
}

/// # Safety
/// Forwards `reovim_getdigits_int` for `reovim-text::spell_suggest_drive`.
#[unsafe(export_name = "reovim_upcall_l3_getdigits_int")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_getdigits_int(
    pp: *mut *mut u8,
    strict: bool,
    def: i32,
) -> i32 {
    // SAFETY: caller guarantees valid pointer to a NUL-terminated byte cursor.
    unsafe {
        crate::value::expression::text::reovim_getdigits_int(
            &raw const crate::value::expression::text::retired::reovim_text_host,
            pp,
            strict,
            def,
        )
    }
}

/// # Safety
/// Forwards `input::buffer::reovim_plain_vgetc` for `reovim-text::spell_suggest_drive`.
#[unsafe(export_name = "reovim_upcall_l3_plain_vgetc")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_plain_vgetc() -> i32 {
    // SAFETY: global input buffer state is live during editor execution.
    unsafe { crate::input::buffer::reovim_plain_vgetc(crate::input::os::os_hf::buffers()) }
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
/// Forwards `command::services::reovim_do_cmdline_cmd` for `reovim-text::spell_language`.
#[unsafe(export_name = "reovim_upcall_l3_do_cmdline_cmd")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_do_cmdline_cmd(cmd: *const u8) {
    // SAFETY: caller guarantees NUL-terminated `cmd`.
    unsafe {
        crate::command::services::reovim_do_cmdline_cmd(
            cmd,
            &raw const crate::command::ex_docmd_retired::reovim_ex_service_host,
        );
    }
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
/// Queries syntax spell-check eligibility for `(w, lnum, col)`.
#[unsafe(export_name = "reovim_upcall_l3_syn_can_spell")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_syn_can_spell(
    w: *mut c_void,
    lnum: i32,
    col: i32,
) -> bool {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe {
        let mut can = false;
        crate::syntax::reovim_syn_get_id(
            w,
            lnum,
            col,
            0,
            &mut can,
            0,
            &raw const crate::syntax::reovim_syntax_host,
        );
        can
    }
}

/// # Safety
/// Checks whether syntax highlighting is present on window `w`.
#[unsafe(export_name = "reovim_upcall_l3_syntax_present")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_syntax_present(w: *mut c_void) -> bool {
    // SAFETY: caller guarantees `w` is a live window pointer.
    unsafe { crate::syntax::reovim_syntax_present(w, &raw const crate::syntax::reovim_syntax_host) }
}

/// # Safety
/// Queries decoration spell state at `(w, lnum, col)`, updating `*previous`.
#[unsafe(export_name = "reovim_upcall_l3_decor_spell_col")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_decor_spell_col(
    w: *mut c_void,
    lnum: i32,
    previous: *mut i32,
    col: i32,
) -> i32 {
    // SAFETY: caller guarantees `w` is a live window pointer and `previous` is writable.
    unsafe {
        let dh = &raw const crate::decoration_retired::reovim_decoration_host;
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<crate::decoration::DecorState>();
        if *previous != lnum {
            crate::decoration::reovim_decor_redraw_reset(w, state, dh);
            crate::decoration::reovim_decor_providers_invoke_spell(
                w,
                lnum - 1,
                col,
                lnum - 1,
                -1,
                (*dh).provider_host(),
            );
            crate::decoration::reovim_decor_redraw_line(w, lnum - 1, state, dh);
            *previous = lnum;
        }
        crate::decoration::decor_redraw_col(w, col, 0, false, state, i32::MAX, dh);
        (*state).spell
    }
}

/// # Safety
/// Saves global `decor_state` into a heap box and zeroes the live `decor_state`.
#[unsafe(export_name = "reovim_upcall_l3_decor_state_push")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_decor_state_push() -> *mut c_void {
    // SAFETY: `decor_state` is a valid global `DecorState`; ownership of saved copy transfers to caller.
    unsafe {
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<crate::decoration::DecorState>();
        let saved = Box::new(core::ptr::read(state));
        core::ptr::write(state, core::mem::zeroed());
        Box::into_raw(saved).cast()
    }
}

/// # Safety
/// Frees the temporary `decor_state` and restores the saved copy returned by `decor_state_push`.
#[unsafe(export_name = "reovim_upcall_l3_decor_state_pop")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_decor_state_pop(saved: *mut c_void) {
    // SAFETY: `saved` was created by `reovim_upcall_l3_decor_state_push`.
    unsafe {
        let state = (&raw mut crate::startup::globals_retired::decor_state)
            .cast::<crate::decoration::DecorState>();
        crate::decoration_lifecycle::reovim_decor_state_free(state);
        let boxed = Box::from_raw(saved.cast::<crate::decoration::DecorState>());
        core::ptr::write(state, *boxed);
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
