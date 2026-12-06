//! Retired `src/nvim/strings.c` symbols, backed directly by `crate::text`, `crate::format`,
//! `crate::value::expression::text`, and `crate::allocation`.
use crate::value::Value;
use core::ffi::{c_char, c_void};

/// # Safety
/// `message` points to a NUL-terminated string.
pub unsafe extern "C" fn reovim_text_gettext(message: *const u8) -> *mut u8 {
    message.cast_mut()
}

use crate::ffi::libc_ext::snprintf;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::startup::globals_retired::{p_arshape, p_tbidi};
unsafe extern "C" fn rem_backslash_c(s: *const u8) -> bool {
    // SAFETY: C callback adapter for L4 rem_backslash upcall.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_rem_backslash(s) }
}

unsafe extern "C" fn alloc_u8(size: usize) -> *mut u8 {
    // SAFETY: Delegates to Neovim's xmalloc allocator for `size` bytes.
    unsafe { crate::allocation::xmalloc(size).cast() }
}

pub(crate) use crate::value::mbyte::retired::utf_ptr2cells as format_cells;

#[inline]
fn arabic_shaping_active(arshape: i32, tbidi: i32) -> bool {
    arshape != 0 && tbidi == 0
}

#[inline]
unsafe fn is_arabic_shaping_enabled() -> bool {
    // SAFETY: `p_arshape` and `p_tbidi` are process-global option cells holding `i32` flags.
    let (arshape, tbidi) = unsafe {
        (
            *(p_arshape.get().cast_const().cast::<i32>()),
            *(p_tbidi.get().cast_const().cast::<i32>()),
        )
    };
    arabic_shaping_active(arshape, tbidi)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FormatErrorAction {
    InternalNullApTypes(String),
    TooManyArgs,
}

fn build_format_error(kind: i32, arg: i32, fmt_s: &str) -> FormatErrorAction {
    if kind == 0 {
        FormatErrorAction::InternalNullApTypes(format!(
            "E1507: Internal error: ap_types or ap_types[idx] is NULL: {arg}: {fmt_s}"
        ))
    } else {
        FormatErrorAction::TooManyArgs
    }
}

pub(crate) unsafe fn format_float(
    out: *mut u8,
    capacity: usize,
    fmt: *const u8,
    value: f64,
) -> i32 {
    // SAFETY: Caller guarantees `out` has `capacity` writable bytes and `fmt` is a valid C format string.
    unsafe { snprintf(out, capacity, fmt, value) }
}

pub(crate) unsafe fn format_pointer(out: *mut u8, capacity: usize, value: *const c_void) -> i32 {
    // SAFETY: Caller guarantees `out` has `capacity` writable bytes; `"%p"` is a valid format string.
    unsafe { snprintf(out, capacity, c"%p".as_ptr().cast(), value) }
}

pub(crate) unsafe fn format_error(kind: i32, arg: i32, fmt: *const u8) {
    // SAFETY: Caller guarantees `fmt` is a valid NUL-terminated string when `kind == 0`.
    let fmt_s = if kind == 0 {
        unsafe { crate::logging::cstr_lossy(fmt) }
    } else {
        std::borrow::Cow::Borrowed("")
    };
    match build_format_error(kind, arg, &fmt_s) {
        FormatErrorAction::InternalNullApTypes(msg) => {
            // SAFETY: `msg` is a valid UTF-8 byte slice for `siemsg_bytes`.
            unsafe { crate::message::siemsg_bytes(msg.as_bytes()) };
        }
        FormatErrorAction::TooManyArgs => {
            // SAFETY: Static NUL-terminated error message literal.
            unsafe {
                crate::message::emsg(c"E767: Too many arguments to printf()".as_ptr().cast());
            }
        }
    }
}

// --- String utilities ------------------------------------------------------------------

pub use crate::allocation::reovim_xstrnsave as xstrnsave;

/// # Safety
/// `string` and `esc_chars` are NUL-terminated strings.
pub unsafe extern "C" fn vim_strsave_escaped(string: *const u8, esc_chars: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `string` and `esc_chars` are valid NUL-terminated strings.
    unsafe { vim_strsave_escaped_ext(string, esc_chars, b'\\' as c_char, false) }
}

/// # Safety
/// `string` and `esc_chars` are NUL-terminated strings.
pub unsafe extern "C" fn vim_strsave_escaped_ext(
    string: *const u8,
    esc_chars: *const u8,
    cc: c_char,
    bsl: bool,
) -> *mut u8 {
    // SAFETY: Caller guarantees `string` and `esc_chars` are valid NUL-terminated strings.
    unsafe {
        crate::text_unicode::reovim_text_escape(
            string,
            esc_chars,
            cc,
            bsl,
            rem_backslash_c,
            utf8proc_grapheme_break_stateful,
            is_arabic_shaping_enabled(),
            alloc_u8,
        )
    }
}

/// # Safety
/// `string` has `length` readable bytes.
pub unsafe extern "C" fn vim_strnsave_unquoted(string: *const u8, length: usize) -> *mut u8 {
    // SAFETY: Caller guarantees `string` has `length` readable bytes.
    unsafe { crate::text_unicode::reovim_text_unquote(string, length, alloc_u8) }
}

pub use crate::upcalls_l4_eval::reovim_upcall_l4e_t_concat_str as concat_str;
pub use crate::upcalls_l4_eval::reovim_upcall_l4e_t_shellescape as vim_strsave_shellescape;
pub use crate::upcalls_l4_eval::reovim_upcall_l4e_t_strcase_save as strcase_save;

/// # Safety
/// `s` is a NUL-terminated string.
pub unsafe extern "C" fn reverse_text(s: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `s` is a valid NUL-terminated string.
    unsafe {
        crate::text_unicode::reovim_text_reverse_clusters(
            s,
            utf8proc_grapheme_break_stateful,
            is_arabic_shaping_enabled(),
            alloc_u8,
        )
    }
}

pub use super::reovim_sort_strings as sort_strings;

unsafe extern "C" fn striequal_compare(a: *const u8, b: *const u8, _len: usize) -> i32 {
    // SAFETY: Caller guarantees `a` and `b` are valid NUL-terminated strings.
    unsafe { super::case_compare::strcasecmp(a, b) }
}

/// # Safety
/// `a` and `b` are nullable NUL-terminated strings.
pub unsafe extern "C" fn striequal(a: *const u8, b: *const u8) -> bool {
    // SAFETY: Caller guarantees `a` and `b` are nullable NUL-terminated strings.
    unsafe { super::reovim_striequal(a, b, striequal_compare) }
}

pub use crate::upcalls_l4_eval::reovim_upcall_l4e_t_strrep as strrep;

// --- Vimscript string builtins ---------------------------------------------------------

macro_rules! string_builtin {
    ($c_name:ident, $id:expr) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c_name(argvars: *mut Value, rettv: *mut Value) {
            // SAFETY: L4 eval string builtin dispatch via link-time upcall.
            unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_f_str_builtin(
                    $id,
                    argvars.cast(),
                    rettv.cast(),
                )
            }
        }
    };
}

string_builtin!(f_charidx, 0);
string_builtin!(f_str2list, 1);
string_builtin!(f_str2nr, 2);
string_builtin!(f_strcharpart, 3);
string_builtin!(f_strchars, 4);
string_builtin!(f_strdisplaywidth, 5);
string_builtin!(f_strgetchar, 6);
string_builtin!(f_stridx, 7);
string_builtin!(f_strlen, 8);
string_builtin!(f_strpart, 9);
string_builtin!(f_strridx, 10);
string_builtin!(f_strtrans, 11);
string_builtin!(f_strutf16len, 12);
string_builtin!(f_tolower, 13);
string_builtin!(f_toupper, 14);
string_builtin!(f_tr, 15);
string_builtin!(f_trim, 16);
string_builtin!(f_utf16idx, 17);

/// # Safety
/// `argvars` and `rettv` follow Neovim's `EvalFunc` ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_byteidx(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_t_byteidx_common(
            argvars.cast(),
            rettv.cast(),
            false,
        )
    }
}

/// # Safety
/// `argvars` and `rettv` follow Neovim's `EvalFunc` ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_byteidxcomp(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_t_byteidx_common(
            argvars.cast(),
            rettv.cast(),
            true,
        )
    }
}

/// # Safety
/// `argvars` and `rettv` follow Neovim's `EvalFunc` ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_strcharlen(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_t_strchar_common(
            argvars.cast(),
            rettv.cast(),
            true,
        )
    }
}

/// # Safety
/// `argvars` and `rettv` follow Neovim's `EvalFunc` ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_string(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_p_f_string(argvars, rettv) }
}

/// # Safety
/// `argvars` and `rettv` follow Neovim's `EvalFunc` ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_strwidth(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    // SAFETY: Caller upholds the `EvalFunc` ABI for `argvars` and `rettv`.
    unsafe {
        let options = crate::value::mbyte::retired::reovim_width_options();
        crate::upcalls_l4_eval::reovim_upcall_l4e_t_f_strwidth(
            argvars.cast(),
            rettv.cast(),
            &raw const options,
            crate::value::mbyte::retired::reovim_unicode_property,
            utf8proc_grapheme_break_stateful,
            is_arabic_shaping_enabled(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_shaping_active_requires_arshape_without_tbidi() {
        assert!(!arabic_shaping_active(0, 0));
        assert!(!arabic_shaping_active(0, 1));
        assert!(arabic_shaping_active(1, 0));
        assert!(!arabic_shaping_active(1, 1));
    }

    #[test]
    fn build_format_error_dispatches_null_ap_types_and_too_many_args() {
        assert_eq!(
            build_format_error(0, 3, "%s %d"),
            FormatErrorAction::InternalNullApTypes(
                "E1507: Internal error: ap_types or ap_types[idx] is NULL: 3: %s %d".to_string()
            )
        );
        assert_eq!(
            build_format_error(1, 0, "%s"),
            FormatErrorAction::TooManyArgs
        );
    }
}
