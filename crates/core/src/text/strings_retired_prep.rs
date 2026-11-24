//! Phase 5 Final-3 Retirement Prep for `src/nvim/strings.c`.
//!
//! Exported symbol inventory of `strings.c.o` (52 symbols — 100% backed by Rust):
//! - 19 Vimscript string builtins:
//!   - 16 direct `reovim_f_*` exports (`f_charidx`, `f_str2list`, `f_str2nr`, `f_strcharpart`,
//!     `f_strchars`, `f_strdisplaywidth`, `f_strgetchar`, `f_stridx`, `f_string`, `f_strlen`,
//!     `f_strpart`, `f_strridx`, `f_strtrans`, `f_strutf16len`, `f_strwidth`, `f_tolower`,
//!     `f_toupper`, `f_tr`, `f_trim`, `f_utf16idx` — note 20 total with `f_byteidx`,
//!     `f_byteidxcomp` -> `reovim_byteidx_common`, `f_strcharlen` -> `reovim_strchar_common`)
//! - 4 keyvalue comparators (`cmp_keyvalue_value`, `cmp_keyvalue_value_i`,
//!   `cmp_keyvalue_value_n`, `cmp_keyvalue_value_ni`) -> staged below via `reovim_cmp_keyvalue`
//! - 13 string utilities (`xstrnsave`, `vim_strsave_escaped`, `vim_strsave_escaped_ext`,
//!   `vim_strnsave_unquoted`, `vim_strsave_shellescape`, `vim_strsave_up`, `vim_strnsave_up`,
//!   `strcase_save`, `concat_str`, `reverse_text`, `sort_strings`, `striequal`, `strrep`)
//!   -> all backed by `crate::text` / `crate::allocation`
//! - 7 printf/format entry points (`vim_snprintf`, `vim_snprintf_add`, `vim_snprintf_safelen`,
//!   `vim_vsnprintf`, `vim_vsnprintf_typval`, `kv_do_printf`, `arena_printf`)
//!   -> all C-variadic except `vim_vsnprintf_typval` (`ap == NULL`), backed by `crate::format`
//! - 5 host/glue symbols (`reovim_format_host`, `reovim_text_format_error`,
//!   `reovim_text_gettext`, `reovim_text_host_format_type`, `reovim_text_type_names`)
//!   -> move into `text/strings_retired.rs` when `strings.c` is removed from `CMakeLists.txt`.

#![allow(dead_code)]

use super::{case_compare, reovim_cmp_keyvalue};
use core::ffi::c_void;

unsafe extern "C" fn compare_plain(mut a: *const u8, mut b: *const u8, _len: usize) -> i32 {
    unsafe {
        loop {
            let ca = *a;
            let cb = *b;
            if ca != cb || ca == 0 {
                return i32::from(ca) - i32::from(cb);
            }
            a = a.add(1);
            b = b.add(1);
        }
    }
}

unsafe extern "C" fn compare_insensitive(a: *const u8, b: *const u8, _len: usize) -> i32 {
    unsafe { case_compare::strcasecmp(a, b) }
}

unsafe extern "C" fn compare_bounded(mut a: *const u8, mut b: *const u8, mut len: usize) -> i32 {
    unsafe {
        while len > 0 {
            let ca = *a;
            let cb = *b;
            if ca != cb || ca == 0 {
                return i32::from(ca) - i32::from(cb);
            }
            a = a.add(1);
            b = b.add(1);
            len -= 1;
        }
        0
    }
}

unsafe extern "C" fn compare_bounded_insensitive(a: *const u8, b: *const u8, len: usize) -> i32 {
    unsafe { case_compare::strncasecmp(a, b, len) }
}

/// Drop-in Rust backing for `cmp_keyvalue_value`.
pub(crate) unsafe fn cmp_keyvalue_value(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { reovim_cmp_keyvalue(a, b, compare_plain) }
}

/// Drop-in Rust backing for `cmp_keyvalue_value_i`.
pub(crate) unsafe fn cmp_keyvalue_value_i(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { reovim_cmp_keyvalue(a, b, compare_insensitive) }
}

/// Drop-in Rust backing for `cmp_keyvalue_value_n`.
pub(crate) unsafe fn cmp_keyvalue_value_n(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { reovim_cmp_keyvalue(a, b, compare_bounded) }
}

/// Drop-in Rust backing for `cmp_keyvalue_value_ni`.
pub(crate) unsafe fn cmp_keyvalue_value_ni(a: *const c_void, b: *const c_void) -> i32 {
    unsafe { reovim_cmp_keyvalue(a, b, compare_bounded_insensitive) }
}

#[cfg(test)]
mod tests {
    use super::super::KeyValue;
    use super::*;

    fn kv(bytes: &mut [u8], len: usize) -> KeyValue {
        KeyValue {
            key: 0,
            value: bytes.as_mut_ptr(),
            length: len,
        }
    }

    #[test]
    fn test_keyvalue_comparators() {
        let mut a = *b"Alpha\0";
        let mut b = *b"alpha\0";
        let ka = kv(&mut a, 5);
        let kb = kv(&mut b, 5);
        let pa = (&raw const ka).cast::<c_void>();
        let pb = (&raw const kb).cast::<c_void>();

        unsafe {
            assert!(cmp_keyvalue_value(pa, pb) < 0);
            assert_eq!(cmp_keyvalue_value_i(pa, pb), 0);
            assert!(cmp_keyvalue_value_n(pa, pb) < 0);
            assert_eq!(cmp_keyvalue_value_ni(pa, pb), 0);
        }

        let mut c = *b"abcX\0";
        let mut d = *b"abcY\0";
        let kc = kv(&mut c, 3);
        let kd = kv(&mut d, 3);
        unsafe {
            assert_eq!(
                cmp_keyvalue_value_n((&raw const kc).cast(), (&raw const kd).cast()),
                0
            );
            assert_eq!(
                cmp_keyvalue_value_ni((&raw const kc).cast(), (&raw const kd).cast()),
                0
            );
        }
    }
}
