//! Retired `src/nvim/strings.c` symbols, backed directly by `crate::text`, `crate::format`,
//! `crate::value::expression::text`, and `crate::allocation`.

use crate::allocation::AllocationHost;
use crate::value::mbyte::MbyteHost;
use crate::value::{Value, ValueHost};
use core::ffi::{c_char, c_void};

/// # Safety
/// `message` points to a NUL-terminated string.
pub unsafe extern "C" fn reovim_text_gettext(message: *const u8) -> *mut u8 {
    message.cast_mut()
}

use crate::ffi::libc_ext::snprintf;
use crate::foundations::memory_retired::reovim_allocation_host;
use crate::grapheme::utf8proc_grapheme_break_stateful;
use crate::startup::globals_retired::{p_arshape, p_tbidi};
unsafe extern "C" fn rem_backslash_c(s: *const u8) -> bool {
    // SAFETY: C callback adapter for L4 rem_backslash upcall.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_rem_backslash(s) }
}
use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
use crate::value::mbyte::retired::{reovim_mbyte_host, utf_ptr2cells};
use crate::value::typval_retired::reovim_value_host;

unsafe extern "C" fn alloc_u8(size: usize) -> *mut u8 {
    unsafe { crate::allocation::xmalloc(size).cast() }
}

#[allow(dead_code)]
pub(crate) fn format_value_host() -> *const ValueHost {
    &raw const reovim_value_host
}

#[allow(dead_code)]
pub(crate) fn format_mbyte_host() -> *const MbyteHost {
    &raw const reovim_mbyte_host
}

pub(crate) fn format_allocation_host() -> *const AllocationHost {
    &raw const reovim_allocation_host
}

pub(crate) unsafe fn format_cells(p: *const u8) -> i32 {
    unsafe { utf_ptr2cells(p) }
}

pub(crate) unsafe fn format_float(
    out: *mut u8,
    capacity: usize,
    fmt: *const u8,
    value: f64,
) -> i32 {
    unsafe { snprintf(out, capacity, fmt, value) }
}

pub(crate) unsafe fn format_pointer(out: *mut u8, capacity: usize, value: *const c_void) -> i32 {
    unsafe { snprintf(out, capacity, c"%p".as_ptr().cast(), value) }
}

pub(crate) unsafe fn format_error(kind: i32, arg: i32, fmt: *const u8) {
    unsafe {
        if kind == 0 {
            let fmt_s = crate::logging::cstr_lossy(fmt);
            let msg =
                format!("E1507: Internal error: ap_types or ap_types[idx] is NULL: {arg}: {fmt_s}");
            crate::message::siemsg_bytes(msg.as_bytes());
        } else {
            crate::message::emsg(c"E767: Too many arguments to printf()".as_ptr().cast());
        }
    }
}

// --- String utilities ------------------------------------------------------------------

/// # Safety
/// `string` has at least `len` readable bytes or is NUL-terminated.
pub unsafe extern "C" fn xstrnsave(string: *const u8, len: usize) -> *mut u8 {
    unsafe { crate::allocation::reovim_xstrnsave(string, len, &raw const reovim_allocation_host) }
}

/// # Safety
/// `string` and `esc_chars` are NUL-terminated strings.
pub unsafe extern "C" fn vim_strsave_escaped(string: *const u8, esc_chars: *const u8) -> *mut u8 {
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
    unsafe {
        crate::text_unicode::reovim_text_escape(
            string,
            esc_chars,
            cc,
            bsl,
            rem_backslash_c,
            utf8proc_grapheme_break_stateful,
            *((&raw const p_arshape).cast::<i32>()) != 0
                && *((&raw const p_tbidi).cast::<i32>()) == 0,
            alloc_u8,
        )
    }
}

/// # Safety
/// `string` has `length` readable bytes.
#[allow(dead_code)]
pub unsafe extern "C" fn vim_strnsave_unquoted(string: *const u8, length: usize) -> *mut u8 {
    unsafe { crate::text_unicode::reovim_text_unquote(string, length, alloc_u8) }
}

/// # Safety
/// `string` is a NUL-terminated string.
pub unsafe extern "C" fn vim_strsave_shellescape(
    string: *const u8,
    do_special: bool,
    do_newline: bool,
) -> *mut u8 {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_t_shellescape(string, do_special, do_newline)
    }
}

/// # Safety
/// `orig` is a NUL-terminated string.
pub unsafe extern "C" fn strcase_save(orig: *const u8, upper: bool) -> *mut u8 {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_strcase_save(orig, upper) }
}

/// # Safety
/// `str1` and `str2` are NUL-terminated strings.
#[allow(dead_code)]
pub unsafe extern "C" fn concat_str(str1: *const u8, str2: *const u8) -> *mut u8 {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_concat_str(str1, str2) }
}

/// # Safety
/// `s` is a NUL-terminated string.
#[allow(dead_code)]
pub unsafe extern "C" fn reverse_text(s: *const u8) -> *mut u8 {
    unsafe {
        crate::text_unicode::reovim_text_reverse_clusters(
            s,
            utf8proc_grapheme_break_stateful,
            *((&raw const p_arshape).cast::<i32>()) != 0
                && *((&raw const p_tbidi).cast::<i32>()) == 0,
            alloc_u8,
        )
    }
}

/// # Safety
/// `strings` points to `count` NUL-terminated string pointers.
#[allow(dead_code)]
pub unsafe extern "C" fn sort_strings(strings: *mut *mut u8, count: i32) {
    unsafe { super::reovim_sort_strings(strings, count) }
}

unsafe extern "C" fn striequal_compare(a: *const u8, b: *const u8, _len: usize) -> i32 {
    unsafe { super::case_compare::strcasecmp(a, b) }
}

/// # Safety
/// `a` and `b` are nullable NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn striequal(a: *const u8, b: *const u8) -> bool {
    unsafe { super::reovim_striequal(a, b, striequal_compare) }
}

/// # Safety
/// `src`, `what`, and `rep` are NUL-terminated strings.
#[allow(dead_code)]
pub unsafe extern "C" fn strrep(src: *const u8, what: *const u8, rep: *const u8) -> *mut u8 {
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_t_strrep(src, what, rep) }
}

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
    unsafe {
        crate::value::expression::evaluator::parser::reovim_f_string(
            &raw const reovim_evaluator_host,
            argvars,
            rettv,
        )
    }
}

/// # Safety
/// `argvars` and `rettv` follow Neovim's `EvalFunc` ABI.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_strwidth(argvars: *mut Value, rettv: *mut Value, _fptr: *mut c_void) {
    unsafe {
        let options = crate::value::mbyte::retired::reovim_width_options();
        crate::upcalls_l4_eval::reovim_upcall_l4e_t_f_strwidth(
            argvars.cast(),
            rettv.cast(),
            &raw const options,
            crate::value::mbyte::retired::reovim_unicode_property,
            utf8proc_grapheme_break_stateful,
            *((&raw const p_arshape).cast::<i32>()) != 0
                && *((&raw const p_tbidi).cast::<i32>()) == 0,
        );
    }
}
