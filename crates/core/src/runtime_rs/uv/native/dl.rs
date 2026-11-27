//! Pure Rust dynamic library loader (`uv_dlopen`, `uv_dlclose`, `uv_dlsym`, `uv_dlerror`).

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

use crate::ffi::libc_ext;

const RTLD_LAZY: c_int = 1;

#[repr(C)]
struct UvLib {
    handle: *mut c_void,
    errmsg: *mut c_char,
}

use crate::ffi::libc_ext::{dlclose, dlerror, dlopen, dlsym, strdup};

unsafe fn set_dlerror(lib: *mut UvLib) -> i32 {
    // SAFETY: Caller provides a live `UvLib`; `dlerror` returns NULL or a NUL-terminated message.
    unsafe {
        if !(*lib).errmsg.is_null() {
            libc_ext::free((*lib).errmsg.cast());
            (*lib).errmsg = ptr::null_mut();
        }
        let msg = dlerror();
        if !msg.is_null() {
            (*lib).errmsg = strdup(msg);
            -1
        } else {
            0
        }
    }
}

/// # Safety
/// `filename` must be NUL-terminated; `lib` must point to writable `[handle, errmsg]` storage.
pub(crate) unsafe fn uv_dlopen(filename: *const u8, lib: *mut c_void) -> i32 {
    // SAFETY: Caller supplies a valid NUL-terminated path and `UvLib` storage.
    unsafe {
        let lib = lib.cast::<UvLib>();
        let _ = dlerror();
        (*lib).errmsg = ptr::null_mut();
        (*lib).handle = dlopen(filename.cast(), RTLD_LAZY);
        if !(*lib).handle.is_null() {
            0
        } else {
            set_dlerror(lib)
        }
    }
}

/// # Safety
/// `lib` must point to a `UvLib` previously initialized by `uv_dlopen`.
pub(crate) unsafe fn uv_dlclose(lib: *mut c_void) {
    // SAFETY: Caller transfers ownership of `UvLib` for teardown.
    unsafe {
        let lib = lib.cast::<UvLib>();
        if !(*lib).errmsg.is_null() {
            libc_ext::free((*lib).errmsg.cast());
            (*lib).errmsg = ptr::null_mut();
        }
        if !(*lib).handle.is_null() {
            let _ = dlclose((*lib).handle);
            (*lib).handle = ptr::null_mut();
        }
    }
}

/// # Safety
/// `lib` must be opened by `uv_dlopen`; `name` must be NUL-terminated; `ptr_out` writable.
pub(crate) unsafe fn uv_dlsym(lib: *mut c_void, name: *const u8, ptr_out: *mut *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `lib`, `name`, and `ptr_out` are valid.
    unsafe {
        let lib = lib.cast::<UvLib>();
        let _ = dlerror();
        *ptr_out = dlsym((*lib).handle, name.cast());
        set_dlerror(lib)
    }
}

/// # Safety
/// `lib` must point to a valid `UvLib`.
pub(crate) unsafe fn uv_dlerror(lib: *const c_void) -> *const u8 {
    // SAFETY: Caller guarantees `lib` is valid.
    unsafe {
        let lib = &*lib.cast::<UvLib>();
        if !lib.errmsg.is_null() {
            lib.errmsg.cast()
        } else {
            c"no error".as_ptr().cast()
        }
    }
}
