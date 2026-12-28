//! Dynamic-library calls for VimL libcall() and libcallnr().
#![allow(dead_code)]
use crate::allocation::xstrdup;
use crate::runtime_rs::uv::os::{self, DynamicLibrary};
use core::{
    ffi::{CStr, c_void},
    mem,
};
use reovim_base::heap_text::HeapText;
use reovim_state::os_libcall::LibcallValue;

/// Returns total system memory in KiB.
pub extern "C" fn entry_os_get_total_mem_kib() -> u64 {
    os::total_memory() / 1024
}

/// Dynamic-library call for VimL `libcall()` and `libcallnr()`.
pub(crate) fn entry_os_libcall(
    libname: Option<&CStr>,
    funcname: Option<&CStr>,
    argv: Option<&CStr>,
    argi: i32,
    want_string: bool,
) -> Option<LibcallValue> {
    let (libname, funcname) = (libname?, funcname?);
    // SAFETY: The Vimscript `libcall` contract allows loading the requested library and requires
    // the target C symbol to match the argument and return ABI; returned strings are duplicated
    // before closing.
    unsafe {
        let library = match DynamicLibrary::open(libname) {
            Ok(library) => library,
            Err(error) => {
                report_error(&error);
                return None;
            }
        };
        let address = match library.symbol(funcname) {
            Ok(address) => address,
            Err(error) => {
                report_error(&error);
                return None;
            }
        };
        if want_string {
            let value = match argv {
                None => mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> *const u8>(
                    address,
                )(argi),
                Some(arg) => mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*const u8) -> *const u8,
                >(address)(arg.as_ptr().cast()),
            };
            let copied = if matches!(value.addr(), 0 | 1 | usize::MAX) {
                None
            } else {
                HeapText::from_raw(xstrdup(value))
            };
            Some(LibcallValue::String(copied))
        } else {
            let number = match argv {
                None => {
                    mem::transmute::<*mut c_void, unsafe extern "C" fn(i32) -> i32>(address)(argi)
                }
                Some(arg) => mem::transmute::<*mut c_void, unsafe extern "C" fn(*const u8) -> i32>(
                    address,
                )(arg.as_ptr().cast()),
            };
            Some(LibcallValue::Number(number))
        }
    }
}

fn report_error(error: &CStr) {
    crate::message::semsg_fmt(
        c"dlerror = \"%s\"",
        &[crate::message::FormatArg::Str(error)],
    );
}
