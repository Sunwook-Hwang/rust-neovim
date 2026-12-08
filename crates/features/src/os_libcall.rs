//! Dynamic-library calls for VimL libcall() and libcallnr().
#![allow(dead_code)]
use crate::allocation::xstrdup;
use crate::runtime_rs::uv::os::{self, DynamicLibrary};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};

/// Returns total system memory in KiB.
pub extern "C" fn entry_os_get_total_mem_kib() -> u64 {
    os::total_memory() / 1024
}

/// # Safety
/// Retains Neovim's `os_libcall` C entry point contract.
pub unsafe extern "C" fn entry_os_libcall(
    libname: *const u8,
    funcname: *const u8,
    argv: *const u8,
    argi: i32,
    str_out: *mut *mut u8,
    int_out: *mut i32,
) -> bool {
    // SAFETY: Caller obeys Neovim's `os_libcall` C ABI contract.
    unsafe {
        if libname.is_null() || funcname.is_null() {
            return false;
        }
        // SAFETY: The libcall ABI allows callers to load the specified local library.
        let mut library = match DynamicLibrary::open(CStr::from_ptr(libname.cast())) {
            Ok(library) => library,
            Err(error) => return report_error(&error),
        };
        let address = match library.symbol(CStr::from_ptr(funcname.cast())) {
            Ok(address) => address,
            Err(error) => return report_error(error),
        };
        // The caller specifies the argument and return types; the function must
        // implement the matching native C ABI. Copy returned strings before closing.
        if !str_out.is_null() {
            let value = if argv.is_null() {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> *const u8>(address)(argi)
            } else {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(*const u8) -> *const u8>(address)(
                    argv,
                )
            };
            *str_out = if matches!(value.addr(), 0 | 1 | usize::MAX) {
                ptr::null_mut()
            } else {
                xstrdup(value)
            };
        } else {
            *int_out = if argv.is_null() {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(address)(argi)
            } else {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(*const u8) -> i32>(address)(argv)
            };
        }
        true
    }
}

fn report_error(error: &CStr) -> bool {
    // SAFETY: error is NUL-terminated and remains valid during message formatting.
    unsafe {
        crate::message::semsg_fmt(
            c"dlerror = \"%s\"".as_ptr().cast(),
            &[crate::message::FormatArg::Str(error.as_ptr().cast())],
        );
    }
    false
}
