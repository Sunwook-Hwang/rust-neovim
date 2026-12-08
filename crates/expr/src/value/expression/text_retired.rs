//! Retired `charset.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, static tables (`g_chartab`, `chartab_initialized`, `transchar_charbuf`),
//! and `reovim_text_host` live here.
#![allow(non_upper_case_globals, dead_code)]
use super::*;

#[inline]
fn curbuf() -> *mut *mut u8 {
    crate::startup::globals_retired::curbuf.get().cast()
}
#[inline]
fn dy_flags() -> *mut u32 {
    crate::startup::globals_retired::dy_flags.get().cast()
}
#[inline]
fn p_arshape() -> *mut i32 {
    crate::startup::globals_retired::p_arshape.get().cast()
}
#[inline]
fn p_tbidi() -> *mut i32 {
    crate::startup::globals_retired::p_tbidi.get().cast()
}
#[cfg(windows)]
use crate::autocmd::retired::p_ssl;
pub(super) use crate::ffi::libc_ext::isspace;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::options::option_retired::c_csh_like_shell as csh_like_shell;
use crate::options::option_retired::c_fish_like_shell as fish_like_shell;
use crate::options::option_retired::c_get_fileformat as get_fileformat;
pub(super) use crate::options::option_retired::c_skip_to_option_part as skip_to_option_part;
pub(super) use crate::paths::retired::entry_path_has_wildcard as path_has_wildcard;
use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_cmdline_var as find_cmdline_var;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_get_cursor_line_ptr as get_cursor_line_ptr;
pub(super) use crate::value::expression::evaluator::parser::encoding::retired::retired_encode_tv2echo as encode_tv2echo;
use crate::value::expression::evaluator::retired::hosts::xmalloc;
pub(super) use crate::value::mbyte::retired::mb_islower;
pub(super) use crate::value::mbyte::retired::mb_isupper;
pub(super) use crate::value::mbyte::retired::mb_tolower;
pub(super) use crate::value::mbyte::retired::mb_toupper;
pub(super) use crate::value::mbyte::retired::utf_char2cells;
pub(super) use crate::value::mbyte::retired::utf_ptr2cells;
pub(super) use crate::value::typval_retired::entry_tv_get_bool_chk as tv_get_bool_chk;
pub(super) use crate::value::typval_retired::entry_tv_get_string as tv_get_string;
pub(super) use crate::value::typval_retired::entry_tv_get_string_chk as tv_get_string_chk;

const BUF_B_CHARTAB: usize = 5592;
const BUF_B_P_ISK: usize = 10448;
const BUF_B_P_LISP: usize = 10544;
use crate::options::ids::{K_OPT_ISFNAME, K_OPT_ISIDENT, K_OPT_ISPRINT};
const K_OPT_DY_FLAG_UHEX: u32 = 0x4;
const EOL_MAC: i32 = 2;
const CAR: i32 = 13;
const MAXCOL: i32 = i32::MAX;
const CT_PRINT_CHAR: u8 = 0x10;
const CT_ID_CHAR: u32 = 0x20;
const CT_FNAME_CHAR: u32 = 0x40;

#[cfg(target_os = "macos")]
pub(super) const ERANGE_VAL: i32 = 34;
#[cfg(not(target_os = "macos"))]
pub(super) const ERANGE_VAL: i32 = 34;

pub(super) use crate::value::abi_types::G_CHARTAB;
thread_local! {
    static CHARTAB_INITIALIZED: core::cell::UnsafeCell<bool> =
        const { core::cell::UnsafeCell::new(false) };
    static TRANSCHAR_CHARBUF: core::cell::UnsafeCell<[u8; 11]> =
        const { core::cell::UnsafeCell::new([0; 11]) };
}

#[inline]
pub(super) fn chartab_initialized_ptr() -> *mut bool {
    CHARTAB_INITIALIZED.with(core::cell::UnsafeCell::get)
}

#[inline]
pub(super) fn transchar_charbuf_ptr() -> *mut u8 {
    TRANSCHAR_CHARBUF.with(core::cell::UnsafeCell::get).cast()
}

#[repr(transparent)]
pub(super) struct TypeNamePtr(*const u8);
// SAFETY: pointers refer to static NUL-terminated byte literals.
unsafe impl Sync for TypeNamePtr {}

pub(super) static TYPE_NAMES: [TypeNamePtr; 14] = [
    TypeNamePtr(c"unknown".as_ptr().cast()),
    TypeNamePtr(c"int".as_ptr().cast()),
    TypeNamePtr(c"long int".as_ptr().cast()),
    TypeNamePtr(c"long long int".as_ptr().cast()),
    TypeNamePtr(c"signed size_t".as_ptr().cast()),
    TypeNamePtr(c"unsigned int".as_ptr().cast()),
    TypeNamePtr(c"unsigned long int".as_ptr().cast()),
    TypeNamePtr(c"unsigned long long int".as_ptr().cast()),
    TypeNamePtr(c"size_t".as_ptr().cast()),
    TypeNamePtr(c"pointer".as_ptr().cast()),
    TypeNamePtr(c"percent".as_ptr().cast()),
    TypeNamePtr(c"char".as_ptr().cast()),
    TypeNamePtr(c"string".as_ptr().cast()),
    TypeNamePtr(c"float".as_ptr().cast()),
];

fn option_string(opt_idx: i32) -> *const u8 {
    // SAFETY: `opt_idx` is a valid global string option index on the editor main thread.
    unsafe {
        let opt = crate::options::retired::get_option(opt_idx);
        let varp = *(opt
            .cast::<u8>()
            .add(crate::options::OPTION_VAR)
            .cast::<*const *const u8>());
        *varp
    }
}

pub(super) fn text_option(kind: i32) -> *const u8 {
    match kind {
        0 => option_string(K_OPT_ISIDENT),
        1 => option_string(K_OPT_ISPRINT),
        _ => option_string(K_OPT_ISFNAME),
    }
}

pub(super) fn text_uhex() -> bool {
    // SAFETY: `dy_flags()` points to the live `'display'` flags cell on the main thread.
    unsafe { ((*dy_flags()) & K_OPT_DY_FLAG_UHEX) != 0 }
}

pub(super) unsafe extern "C" fn text_buffer_table(buffer: *mut c_void) -> *mut u64 {
    // SAFETY: Caller supplies a live `buf_T*` whose `b_chartab` sits at `BUF_B_CHARTAB`.
    unsafe { buffer.cast::<u8>().add(BUF_B_CHARTAB).cast::<u64>() }
}

pub(super) unsafe extern "C" fn text_buffer_keyword(buffer: *mut c_void) -> *const u8 {
    // SAFETY: Caller supplies a live `buf_T*` whose `b_p_isk` sits at `BUF_B_P_ISK`.
    unsafe { *(buffer.cast::<u8>().add(BUF_B_P_ISK).cast::<*const u8>()) }
}

pub(super) unsafe extern "C" fn text_buffer_lisp(buffer: *mut c_void) -> bool {
    // SAFETY: Caller supplies a live `buf_T*` whose `b_p_lisp` sits at `BUF_B_P_LISP`.
    unsafe { *(buffer.cast::<u8>().add(BUF_B_P_LISP).cast::<i32>()) != 0 }
}

pub(super) use crate::filesystem::buffered::errno_ptr as text_errno;

pub(super) fn text_shell_kind(kind: i32) -> bool {
    // SAFETY: Queries `'shell'` flavor flags on the editor main thread.
    unsafe {
        if kind == 0 {
            csh_like_shell() != 0
        } else {
            fish_like_shell()
        }
    }
}

pub(super) unsafe extern "C" fn text_cmdline_var(p: *const u8, len: *mut usize) -> i32 {
    // SAFETY: Caller supplies a valid C string pointer `p` and writable `len` out-pointer.
    unsafe { find_cmdline_var(p, len) as i32 }
}

pub(super) unsafe extern "C" fn text_gettext(message: *const u8) -> *mut u8 {
    // SAFETY: Caller supplies a valid NUL-terminated message string.
    unsafe { crate::os_shell::reovim_text_gettext(message).cast_mut() }
}

pub(super) unsafe extern "C" fn text_format_error(
    kind: i32,
    arg: i32,
    one: *const u8,
    two: *const u8,
) {
    // SAFETY: Caller supplies valid NUL-terminated `one`/`two` diagnostic strings on the main thread.
    unsafe {
        use crate::message::{FormatArg, semsg_fmt};
        let gt =
            |s: &'static core::ffi::CStr| crate::os_shell::reovim_text_gettext(s.as_ptr().cast());
        match kind {
            0 => {
                semsg_fmt(
                    gt(c"E1505: Invalid format specifier: %s"),
                    &[FormatArg::Str(one)],
                );
            }
            1 => {
                semsg_fmt(
                    gt(c"E1502: Positional argument %d used as field width reused as different type: %s/%s"),
                    &[
                        FormatArg::Signed(i64::from(arg)),
                        FormatArg::Str(one),
                        FormatArg::Str(two),
                    ],
                );
            }
            2 => {
                semsg_fmt(
                    gt(c"E1504: Positional argument %d type used inconsistently: %s/%s"),
                    &[
                        FormatArg::Signed(i64::from(arg)),
                        FormatArg::Str(one),
                        FormatArg::Str(two),
                    ],
                );
            }
            3 => {
                semsg_fmt(
                    gt(c"E1510: Value too large: %.*s"),
                    &[FormatArg::Signed(i64::from(arg)), FormatArg::Str(one)],
                );
            }
            4 => {
                semsg_fmt(
                    gt(c"E1500: Cannot mix positional and non-positional arguments: %s"),
                    &[FormatArg::Str(one)],
                );
            }
            5 => {
                semsg_fmt(
                    gt(c"E1501: format argument %d unused in $-style format: %s"),
                    &[FormatArg::Signed(i64::from(arg)), FormatArg::Str(one)],
                );
            }
            6 => {
                semsg_fmt(
                    gt(c"E1503: Positional argument %d out of bounds: %s"),
                    &[FormatArg::Signed(i64::from(arg)), FormatArg::Str(one)],
                );
            }
            _ => {}
        }
    }
}

pub(super) fn text_windows_quote() -> bool {
    #[cfg(windows)]
    {
        // SAFETY: `p_ssl` is a live global option cell on the editor main thread.
        unsafe { *p_ssl.get() == 0 }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// # Safety
/// Returns a pointer to the global 256-byte character table owned by `charset.c`.
pub extern "C" fn reovim_chartab() -> *const u8 {
    G_CHARTAB.get().cast_const().cast()
}

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `charset.c`; same contract as the C function.
        #[allow(unused_unsafe)]
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the C entry-point contract of retired `charset.c`.
            unsafe { $body }
        }
    };
    (internal $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Internal Rust entry point of the retired `charset.c`.
        #[allow(unused_unsafe)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the internal Rust entry-point contract of retired `charset.c`.
            unsafe { $body }
        }
    };
}

entry!(internal "init_chartab", entry_init_chartab, () -> i32,
    reovim_buf_init_chartab((*curbuf()).cast(), true));
entry!(internal "buf_init_chartab", entry_buf_init_chartab, (buf: *mut c_void, global: bool) -> i32,
    reovim_buf_init_chartab(buf, global));
entry!(internal "check_isopt", entry_check_isopt, (var: *mut u8) -> i32,
    reovim_parse_isopt(var, ptr::null_mut(), true));
entry!(internal "trans_characters", entry_trans_characters, (buf: *mut u8, bufsize: i32) -> (),
    reovim_trans_characters(buf, bufsize));
entry!(internal "transstr_len", entry_transstr_len, (s: *const u8, untab: bool) -> usize,
    reovim_transstr_len(s, untab));
entry!(internal "transstr_buf", entry_transstr_buf,
    (s: *const u8, slen: isize, buf: *mut u8, buflen: usize, untab: bool) -> usize,
    reovim_transstr_buf(s, slen, buf, buflen, untab));
entry!(internal "transstr", entry_transstr, (s: *const u8, untab: bool) -> *mut u8,
    reovim_transstr(s, untab));
entry!(internal "kv_transstr", entry_kv_transstr,
    (builder: *mut StringBuilder, s: *const u8, untab: bool) -> usize,
    reovim_kv_transstr(builder, s, untab));
entry!(internal "str_foldcase", entry_str_foldcase,
    (s: *mut u8, orglen: i32, buf: *mut u8, buflen: i32) -> *mut u8,
    reovim_str_foldcase(s, orglen, buf, buflen));
entry!(internal "transchar", entry_transchar, (c: i32) -> *mut u8, {
    let decoded = if c < 0 { (c.wrapping_neg() >> 8) & 0xff } else { c };
    crate::text::reovim_text_translate(
        c,
        transchar_charbuf_ptr(),
        G_CHARTAB.get().cast_const().cast(),
        *chartab_initialized_ptr(),
        !(*curbuf()).is_null() && decoded == CAR && get_fileformat((*curbuf()).cast()) == EOL_MAC,
        ((*dy_flags()) & K_OPT_DY_FLAG_UHEX) != 0,
    )
});
entry!("transchar_buf", entry_transchar_buf, (buf: *const c_void, c: i32) -> *mut u8, {
    let decoded = if c < 0 { (c.wrapping_neg() >> 8) & 0xff } else { c };
    crate::text::reovim_text_translate(
        c,
        transchar_charbuf_ptr(),
        G_CHARTAB.get().cast_const().cast(),
        *chartab_initialized_ptr(),
        !buf.is_null() && decoded == CAR && get_fileformat(buf) == EOL_MAC,
        ((*dy_flags()) & K_OPT_DY_FLAG_UHEX) != 0,
    )
});
entry!(internal "transchar_byte", entry_transchar_byte, (c: i32) -> *mut u8,
    reovim_transchar_byte_buf((*curbuf()).cast(), c));
entry!(internal "transchar_byte_buf", entry_transchar_byte_buf, (buf: *const c_void, c: i32) -> *mut u8,
    reovim_transchar_byte_buf(buf, c));
entry!("transchar_nonprint", entry_transchar_nonprint,
(buf: *const c_void, charbuf: *mut u8, c: i32) -> (),
crate::text::reovim_text_nonprint(
    charbuf,
    c,
    !buf.is_null() && c == CAR && get_fileformat(buf) == EOL_MAC,
    ((*dy_flags()) & K_OPT_DY_FLAG_UHEX) != 0,
));
entry!("transchar_hex", entry_transchar_hex, (buf: *mut u8, c: i32) -> usize,
    crate::text::reovim_text_hexchar(buf, c));
entry!("rl_mirror_ascii", entry_rl_mirror_ascii, (s: *mut u8, end: *mut u8) -> (),
    crate::text::reovim_text_reverse(s, end));
entry!(internal "byte2cells", entry_byte2cells, (b: i32) -> i32,
    crate::text::reovim_text_byte_cells(b, G_CHARTAB.get().cast_const().cast()));
entry!("char2cells", entry_char2cells, (c: i32) -> i32,
    reovim_char2cells(c));
entry!("ptr2cells", entry_ptr2cells, (p: *const u8) -> i32,
    reovim_ptr2cells(p));
entry!(internal "vim_strsize", entry_vim_strsize, (s: *const u8) -> i32, {
    let options = crate::value::mbyte::retired::reovim_width_options();
    crate::text::reovim_text_screen_size(
        s,
        MAXCOL,
        &raw const options,
        crate::value::mbyte::retired::reovim_unicode_property,
        utf8proc_grapheme_break_stateful,
        (*p_arshape()) != 0 && (*p_tbidi()) == 0,
    )
});
entry!("vim_strnsize", entry_vim_strnsize, (s: *const u8, len: i32) -> i32, {
    let options = crate::value::mbyte::retired::reovim_width_options();
    crate::text::reovim_text_screen_size(
        s,
        len,
        &raw const options,
        crate::value::mbyte::retired::reovim_unicode_property,
        utf8proc_grapheme_break_stateful,
        (*p_arshape()) != 0 && (*p_tbidi()) == 0,
    )
});
entry!("vim_isIDc", entry_vim_is_idc, (c: i32) -> bool,
    crate::text::reovim_text_chartab(c, G_CHARTAB.get().cast_const().cast(), CT_ID_CHAR, false));
entry!(internal "vim_iswordc", entry_vim_iswordc, (c: i32) -> bool,
crate::unicode::reovim_isword(
    c,
    (*curbuf()).add(BUF_B_CHARTAB).cast(),
    crate::value::mbyte::retired::reovim_unicode_property,
));
entry!("vim_iswordc_tab", entry_vim_iswordc_tab, (c: i32, chartab: *const u64) -> bool, {
    reovim_base::unicode::iswordc_tab(c, &*chartab.cast::<[u64; 4]>())
});
entry!(internal "vim_iswordc_buf", entry_vim_iswordc_buf, (c: i32, buf: *mut c_void) -> bool,
crate::unicode::reovim_isword(
    c,
    buf.cast::<u8>().add(BUF_B_CHARTAB).cast(),
    crate::value::mbyte::retired::reovim_unicode_property,
));
entry!(internal "vim_iswordp", entry_vim_iswordp, (p: *const u8) -> bool,
    reovim_vim_iswordp_buf(p, (*curbuf()).cast()));
entry!(internal "vim_iswordp_buf", entry_vim_iswordp_buf, (p: *const u8, buf: *mut c_void) -> bool,
    reovim_vim_iswordp_buf(p, buf));
entry!("vim_isfilec", entry_vim_isfilec, (c: i32) -> bool,
    crate::text::reovim_text_chartab(c, G_CHARTAB.get().cast_const().cast(), CT_FNAME_CHAR, true));
entry!("vim_is_fname_char", entry_vim_is_fname_char, (c: i32) -> bool,
    crate::text::reovim_text_fname(c, G_CHARTAB.get().cast_const().cast()));
entry!(internal "vim_isfilec_or_wc", entry_vim_isfilec_or_wc, (c: i32) -> bool,
    reovim_vim_isfilec_or_wc(c));
entry!("vim_isprintc", entry_vim_isprintc, (c: i32) -> bool, {
    if c < 0x100 {
        return c > 0 && ((*G_CHARTAB.get())[c as usize] & CT_PRINT_CHAR) != 0;
    }
    crate::unicode::reovim_isprint(c, G_CHARTAB.get().cast_const().cast())
});
entry!(internal "getwhitecols_curline", entry_getwhitecols_curline, () -> isize,
    crate::text::reovim_text_white_columns(get_cursor_line_ptr()));
entry!(internal "getwhitecols", entry_getwhitecols, (p: *const u8) -> isize,
    crate::text::reovim_text_white_columns(p));
entry!("skiptowhite_esc", entry_skiptowhite_esc, (p: *const u8) -> *mut u8,
    crate::text::reovim_text_skip_escaped(p));
entry!(internal "skip_to_newline", entry_skip_to_newline, (p: *const u8) -> *mut u8,
    crate::text::reovim_text_to_newline(p));
entry!(internal "try_getdigits", entry_try_getdigits, (pp: *mut *mut u8, nr: *mut i64) -> bool,
    reovim_try_getdigits(pp, nr));
entry!(internal "getdigits", entry_getdigits, (pp: *mut *mut u8, strict: bool, def: i64) -> i64,
    reovim_getdigits(pp, strict, def));
entry!(internal "getdigits_int", entry_getdigits_int, (pp: *mut *mut u8, strict: bool, def: i32) -> i32,
    reovim_getdigits_int(pp, strict, def));
entry!(internal "getdigits_long", entry_getdigits_long,
    (pp: *mut *mut u8, strict: bool, def: core::ffi::c_long) -> core::ffi::c_long,
    reovim_getdigits_long(pp, strict, def));
entry!(internal "getdigits_int32", entry_getdigits_int32, (pp: *mut *mut u8, strict: bool, def: i32) -> i32,
    reovim_getdigits_int32(pp, strict, def));
entry!("vim_isblankline", entry_vim_isblankline, (lbuf: *mut u8) -> bool,
    crate::text::reovim_text_blank(lbuf));
entry!("vim_str2nr", entry_vim_str2nr,
    (start: *const u8, prep: *mut i32, len: *mut i32, what: i32, nptr: *mut i64, unptr: *mut u64, maxlen: i32, strict: bool, overflow: *mut bool) -> (),
    crate::text::reovim_text_str2nr(start, prep, len, what, nptr, unptr, maxlen, strict, overflow));
entry!("hex2nr", entry_hex2nr, (c: i32) -> i32,
    crate::text::reovim_text_hex(c));
entry!("hexhex2nr", entry_hexhex2nr, (p: *const u8) -> i32,
    crate::text::reovim_text_hexbyte(p));
entry!("rem_backslash", entry_rem_backslash, (s: *const u8) -> bool,
    reovim_rem_backslash(s));
entry!("backslash_halve", entry_backslash_halve, (p: *mut u8) -> (),
    crate::text::reovim_text_halve(p, entry_rem_backslash));
entry!("backslash_halve_save", entry_backslash_halve_save, (p: *const u8) -> *mut u8,
    crate::text::reovim_text_halve_save(p, entry_rem_backslash, xmalloc));
