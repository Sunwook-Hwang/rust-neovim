//! Dynamic-library calls for VimL libcall() and libcallnr().
use crate::allocation::xstrdup;
use core::{
    ffi::{c_char, c_void},
    mem, ptr,
};

unsafe extern "C" {
    fn uv_dlopen(name: *const u8, lib: *mut c_void) -> i32;
    fn uv_dlsym(lib: *mut c_void, name: *const u8, out: *mut *mut c_void) -> i32;
    fn uv_dlerror(lib: *const c_void) -> *const u8;
    fn uv_dlclose(lib: *mut c_void);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_os_libcall(
    libname: *const u8,
    funcname: *const u8,
    string: *const u8,
    int: i32,
    string_result: *mut *mut u8,
    int_result: *mut i32,
    lib: *mut c_void,
    error_fmt: *const c_char,
) -> bool {
    unsafe {
        if libname.is_null() || funcname.is_null() {
            return false;
        }
        let mut address = ptr::null_mut();
        if uv_dlopen(libname, lib) != 0 || uv_dlsym(lib, funcname, &mut address) != 0 {
            crate::message::semsg_fmt(
                error_fmt.cast(),
                &[crate::message::FormatArg::Str(uv_dlerror(lib))],
            );
            uv_dlclose(lib);
            return false;
        }
        // The caller specifies the argument and return types; the function must
        // implement the matching native C ABI. Copy returned strings before closing.
        if !string_result.is_null() {
            let value = if string.is_null() {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> *const u8>(address)(int)
            } else {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(*const u8) -> *const u8>(address)(
                    string,
                )
            };
            *string_result = if matches!(value.addr(), 0 | 1 | usize::MAX) {
                ptr::null_mut()
            } else {
                xstrdup(value)
            };
        } else {
            *int_result = if string.is_null() {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(address)(int)
            } else {
                mem::transmute::<*mut c_void, unsafe extern "C" fn(*const u8) -> i32>(address)(
                    string,
                )
            };
        }
        uv_dlclose(lib);
        true
    }
}
