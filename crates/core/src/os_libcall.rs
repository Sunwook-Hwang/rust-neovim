//! Dynamic-library calls for VimL libcall() and libcallnr().
use crate::allocation::xstrdup;
use core::{ffi::c_void, mem, ptr};

unsafe extern "C" {
    fn uv_dlopen(name: *const u8, lib: *mut c_void) -> i32;
    fn uv_dlsym(lib: *mut c_void, name: *const u8, out: *mut *mut c_void) -> i32;
    fn uv_dlerror(lib: *const c_void) -> *const u8;
    fn uv_dlclose(lib: *mut c_void);
    fn uv_get_total_memory() -> u64;
}

/// # Safety
/// Retains Neovim's `os_get_total_mem_kib` C entry point contract.
#[unsafe(export_name = "os_get_total_mem_kib")]
pub unsafe extern "C" fn entry_os_get_total_mem_kib() -> u64 {
    unsafe { uv_get_total_memory() / 1024 }
}

/// # Safety
/// Retains Neovim's `os_libcall` C entry point contract.
#[unsafe(export_name = "os_libcall")]
pub unsafe extern "C" fn entry_os_libcall(
    libname: *const u8,
    funcname: *const u8,
    argv: *const u8,
    argi: i32,
    str_out: *mut *mut u8,
    int_out: *mut i32,
) -> bool {
    unsafe {
        if libname.is_null() || funcname.is_null() {
            return false;
        }
        // `uv_lib_t` is `{ void *handle; char *errmsg; }` on Unix and Windows;
        // four pointer-sized slots leave safe headroom with pointer alignment.
        let mut library = [ptr::null_mut::<c_void>(); 4];
        let lib: *mut c_void = library.as_mut_ptr().cast();
        let mut address = ptr::null_mut();
        if uv_dlopen(libname, lib) != 0 || uv_dlsym(lib, funcname, &mut address) != 0 {
            crate::message::semsg_fmt(
                c"dlerror = \"%s\"".as_ptr().cast(),
                &[crate::message::FormatArg::Str(uv_dlerror(lib))],
            );
            uv_dlclose(lib);
            return false;
        }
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
        uv_dlclose(lib);
        true
    }
}
