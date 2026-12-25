//! Retired `charset.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, static tables (`g_chartab`, `chartab_initialized`, `transchar_charbuf`),
//! and `reovim_text_host` live here.
#![allow(non_upper_case_globals, dead_code)]
use super::*;

/// curbuf's 'fileformat' (C `transchar_byte` and `transstr` show CR by it).
pub fn curbuf_fileformat() -> reovim_base::text::FileFormat {
    reovim_base::typed_refs::buffer_file_format(crate::value::window::host::curbuf_live())
}
#[cfg(windows)]
use crate::autocmd::retired::p_ssl;
pub(super) use crate::ffi::libc_ext::isspace;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::options::option_retired::c_csh_like_shell as csh_like_shell;
use crate::options::option_retired::c_fish_like_shell as fish_like_shell;
pub(super) use crate::options::option_retired::c_skip_to_option_part as skip_to_option_part;
pub(super) use crate::paths::retired::entry_path_has_wildcard as path_has_wildcard;
use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_find_cmdline_var as find_cmdline_var;
pub(super) use crate::value::control::reovim_value_bool_checked as tv_get_bool_chk;
pub(super) use crate::value::control::reovim_value_get_string as tv_get_string;
pub(super) use crate::value::control::reovim_value_string_checked as tv_get_string_chk;
pub(super) use crate::value::expression::evaluator::parser::encoding::retired::retired_encode_tv2echo as encode_tv2echo;
use crate::value::expression::evaluator::retired::hosts::xmalloc;
pub(super) use crate::value::mbyte::retired::mb_islower;
pub(super) use crate::value::mbyte::retired::mb_isupper;
pub(super) use crate::value::mbyte::retired::mb_tolower;
pub(super) use crate::value::mbyte::retired::mb_toupper;
pub(super) use crate::value::mbyte::retired::utf_char2cells;
pub(super) use crate::value::mbyte::retired::utf_ptr2cells;

const K_OPT_DY_FLAG_UHEX: u32 = 0x4;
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

/// Keeps `text` in the static buffer that `transchar()` returns.
pub(super) fn store_transchar(text: [u8; 11]) -> *mut u8 {
    // SAFETY: a main-thread cell; no reference to it is kept anywhere.
    unsafe { *transchar_charbuf_ptr().cast::<[u8; 11]>() = text };
    transchar_charbuf_ptr()
}

/// The option that says which characters are identifier (0), printable (1) or file name characters.
pub(super) fn text_option(kind: i32) -> reovim_base::option_values::OptionTextRef {
    match kind {
        0 => reovim_base::option_values::ISIDENT.read(),
        1 => reovim_base::option_values::ISPRINT.read(),
        _ => reovim_base::option_values::ISFNAME.read(),
    }
}

pub(super) fn text_uhex() -> bool {
    reovim_base::editor_globals::DY_FLAGS.intersects(K_OPT_DY_FLAG_UHEX)
}

pub(super) use crate::filesystem::buffered::errno_ptr as text_errno;

pub(super) fn text_shell_kind(kind: i32) -> bool {
    if kind == 0 {
        csh_like_shell() != 0
    } else {
        fish_like_shell()
    }
}

pub(super) unsafe extern "C" fn text_cmdline_var(p: *const u8, len: *mut usize) -> i32 {
    // SAFETY: Caller supplies a valid C string pointer `p` and writable `len` out-pointer.
    unsafe { find_cmdline_var(p, len) as i32 }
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

/// `transchar_buf()`: the text shown for `c` in a buffer, in the static buffer of `charset.c`.
#[unsafe(no_mangle)]
pub extern "C" fn transchar_buf(buf: Option<LiveBuffer<'_>>, c: i32) -> *mut u8 {
    super::transchar_static(c, buffer_file_format(buf))
}

/// `transchar_nonprint()`: the text of an unprintable byte.
#[unsafe(no_mangle)]
pub extern "C" fn transchar_nonprint(buf: Option<LiveBuffer<'_>>, charbuf: &mut [u8; 5], c: i32) {
    crate::text::nonprint_bytes(charbuf, c, buffer_file_format(buf), text_uhex());
}

/// `vim_strnsize()`: the number of cells of the first `len` bytes of `s`.
///
/// # Safety
/// `s` is null, or readable for `len` bytes or up to its NUL.
#[unsafe(export_name = "vim_strnsize")]
pub unsafe extern "C" fn vim_strnsize(s: *const u8, len: i32) -> i32 {
    // SAFETY: the caller's contract is that of the callee; the options are a live local.
    unsafe {
        let options = crate::value::mbyte::retired::reovim_width_options();
        crate::text::reovim_text_screen_size(
            s,
            len,
            &raw const options,
            crate::value::mbyte::retired::reovim_unicode_property,
            utf8proc_grapheme_break_stateful,
            reovim_base::live_state::arabic_shaping(),
        )
    }
}

/// `vim_isIDc()`: a character of 'isident'.
#[unsafe(export_name = "vim_isIDc")]
pub extern "C" fn is_id_char(c: i32) -> bool {
    host::with_chartab_state(|table, _| crate::text::chartab_has_mask(c, table, CT_ID_CHAR, false))
}

/// `vim_iswordc_tab()`: a keyword character by the table of a buffer.
#[unsafe(no_mangle)]
pub extern "C" fn vim_iswordc_tab(c: i32, chartab: &[u64; 4]) -> bool {
    reovim_base::unicode::iswordc_tab(c, chartab)
}

/// `vim_isfilec()`: a character of 'isfname'.
#[unsafe(export_name = "vim_isfilec")]
pub extern "C" fn vim_isfilec(c: i32) -> bool {
    host::with_chartab_state(|table, _| {
        crate::text::chartab_has_mask(c, table, CT_FNAME_CHAR, true)
    })
}

/// `vim_is_fname_char()`: a character of 'isfname', or one of the four that a file name may have.
#[unsafe(export_name = "vim_is_fname_char")]
pub extern "C" fn vim_is_fname_char(c: i32) -> bool {
    c >= 0x100
        || (c > 0 && host::with_chartab_state(|table, _| crate::text::is_fname_char(c, table)))
}

/// `vim_isprintc()`: a character that is shown as itself.
#[unsafe(export_name = "vim_isprintc")]
pub extern "C" fn vim_isprintc(c: i32) -> bool {
    host::with_chartab_state(|table, _| crate::unicode::isprint_with_chartab(c, table))
}

/// `backslash_halve()`: drops, in place, the backslashes that `rem_backslash()` names.
///
/// # Safety
/// `p` is a writable C string.
#[unsafe(export_name = "backslash_halve")]
pub unsafe extern "C" fn backslash_halve(p: *mut u8) {
    // SAFETY: the caller's contract is that of the callee.
    unsafe { crate::text::reovim_text_halve(p, reovim_rem_backslash) }
}

/// `backslash_halve_save()`: `backslash_halve()` on an allocated copy.
///
/// # Safety
/// `p` is a C string.
#[unsafe(export_name = "backslash_halve_save")]
pub unsafe extern "C" fn backslash_halve_save(p: *const u8) -> *mut u8 {
    // SAFETY: the caller's contract is that of the callee.
    unsafe { crate::text::reovim_text_halve_save(p, reovim_rem_backslash, xmalloc) }
}
