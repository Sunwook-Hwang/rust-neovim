//! Retired `garray.c` (REOVIM_RUST_CORE): its C entry points, the `reovim_array_host` table and
//! the `static` warning callback the table named now live here. The kernels stay in
//! `crate::garray`; every entry point calls them with this table, exactly as the C wrappers did
//! (checked by `tests/core_retired_garray_memory_verify.py`).
#![allow(non_upper_case_globals)]
use super::memory_retired::{xfree, xmalloc, xrealloc};
use crate::garray::{
    ArrayHost, GArray, reovim_ga_append, reovim_ga_append_via_ptr, reovim_ga_clear,
    reovim_ga_clear_strings, reovim_ga_concat, reovim_ga_concat_len, reovim_ga_concat_strings,
    reovim_ga_grow, reovim_ga_init, reovim_ga_remove_duplicate_strings, reovim_ga_set_growsize,
};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn sort_strings(files: *mut *mut u8, count: i32);
    fn path_fnamecmp(a: *const u8, b: *const u8) -> i32;
    fn logmsg(
        level: i32,
        context: *const u8,
        function: *const u8,
        line: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}

/// `LOGLVL_WRN` of `log.h`.
const LOGLVL_WRN: i32 = 3;

/// The `static reovim_array_warn` callback: `WLOG(...)` expands to
/// `logmsg(LOGLVL_WRN, NULL, __func__, __LINE__, true, ...)`; `__func__` and `__LINE__` are
/// those of the retired file so log lines stay byte-identical.
unsafe extern "C" fn reovim_array_warn(kind: i32, a: usize, b: usize) {
    let function = c"reovim_array_warn".as_ptr().cast();
    unsafe {
        if kind == 0 {
            let format = c"trying to set an invalid ga_growsize: %d".as_ptr().cast();
            logmsg(
                LOGLVL_WRN,
                core::ptr::null(),
                function,
                22,
                true,
                format,
                a as i32,
            );
        } else if kind == 1 {
            let format = c"ga_growsize(%d) is less than 1".as_ptr().cast();
            logmsg(
                LOGLVL_WRN,
                core::ptr::null(),
                function,
                24,
                true,
                format,
                a as i32,
            );
        } else {
            let format = c"wrong item size (%zu), should be %d".as_ptr().cast();
            logmsg(
                LOGLVL_WRN,
                core::ptr::null(),
                function,
                26,
                true,
                format,
                a,
                b as i32,
            );
        }
    }
}

// SAFETY: the table holds only function pointers and is never mutated.
unsafe impl Sync for ArrayHost {}

#[unsafe(no_mangle)]
pub static reovim_array_host: ArrayHost = ArrayHost {
    alloc: xmalloc,
    realloc: xrealloc,
    free: xfree,
    sort: sort_strings,
    compare: path_fnamecmp,
    warn: reovim_array_warn,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// `gap` (and any string argument) satisfies the C `garray_T` contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $kernel(&raw const reovim_array_host, $($arg),*) }
        }
    )*};
}
entry! {
    ga_clear => reovim_ga_clear(gap: *mut GArray) -> ();
    ga_clear_strings => reovim_ga_clear_strings(gap: *mut GArray) -> ();
    ga_init => reovim_ga_init(gap: *mut GArray, itemsize: i32, growsize: i32) -> ();
    ga_set_growsize => reovim_ga_set_growsize(gap: *mut GArray, growsize: i32) -> ();
    ga_grow => reovim_ga_grow(gap: *mut GArray, n: i32) -> ();
    ga_remove_duplicate_strings => reovim_ga_remove_duplicate_strings(gap: *mut GArray) -> ();
    ga_concat_strings => reovim_ga_concat_strings(gap: *const GArray, sep: *const u8) -> *mut u8;
    ga_concat => reovim_ga_concat(gap: *mut GArray, s: *const u8) -> ();
    ga_concat_len => reovim_ga_concat_len(gap: *mut GArray, s: *const u8, len: usize) -> ();
    ga_append => reovim_ga_append(gap: *mut GArray, c: u8) -> ();
    ga_append_via_ptr => reovim_ga_append_via_ptr(gap: *mut GArray, item_size: usize) -> *mut u8;
}
