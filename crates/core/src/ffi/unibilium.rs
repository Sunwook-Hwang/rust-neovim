//! Centralized `unibilium` external C bindings.

use core::ffi::{c_char, c_void};

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    pub(crate) fn unibi_from_term(term: *const c_char) -> *mut c_void;
    pub(crate) fn unibi_destroy(ut: *mut c_void);
    pub(crate) fn unibi_get_bool(ut: *const c_void, v: i32) -> i32;
    pub(crate) fn unibi_get_num(ut: *const c_void, v: i32) -> i32;
    pub(crate) fn unibi_get_str(ut: *const c_void, v: i32) -> *const c_char;
    pub(crate) fn unibi_count_ext_bool(ut: *const c_void) -> usize;
    pub(crate) fn unibi_get_ext_bool_name(ut: *const c_void, i: usize) -> *const c_char;
    pub(crate) fn unibi_count_ext_str(ut: *const c_void) -> usize;
    pub(crate) fn unibi_get_ext_str_name(ut: *const c_void, i: usize) -> *const c_char;
    pub(crate) fn unibi_get_ext_str(ut: *const c_void, i: usize) -> *const c_char;
}
