//! Shared libraries (`uv_dlopen`, `uv_dlsym`, `uv_dlclose`), with the error texts of the system.

use crate::ffi::libc_ext::{dlclose, dlerror, dlopen, dlsym};
use core::ffi::{CStr, c_int, c_void};
use core::ptr::NonNull;
use std::ffi::CString;

const RTLD_LAZY: c_int = 1;

/// A library that is open; dropping it closes it.
pub struct DynamicLibrary(NonNull<c_void>);

impl DynamicLibrary {
    /// # Safety
    /// Opening a library runs its initializers in this process.
    pub unsafe fn open(path: &CStr) -> Result<Self, CString> {
        last_error();
        // SAFETY: the path ends with a NUL, and the caller answers for the initializers.
        let handle = unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
        NonNull::new(handle)
            .map(Self)
            .ok_or_else(|| last_error().unwrap_or_else(|| c"no error".to_owned()))
    }

    /// The address of `name`. A symbol may have the address NULL: only the error text says that it is missing.
    pub fn symbol(&self, name: &CStr) -> Result<*mut c_void, CString> {
        last_error();
        // SAFETY: the library is open while `self` lives, and the name ends with a NUL.
        let address = unsafe { dlsym(self.0.as_ptr(), name.as_ptr()) };
        last_error().map_or(Ok(address), Err)
    }

    /// Leaves the library open to the end of the process.
    pub fn keep_loaded(self) {
        core::mem::forget(self);
    }
}

impl Drop for DynamicLibrary {
    fn drop(&mut self) {
        // SAFETY: the handle came from `dlopen` and is closed once.
        let _ = unsafe { dlclose(self.0.as_ptr()) };
    }
}

/// Takes the error that waits; the system forgets it with this call.
fn last_error() -> Option<CString> {
    // SAFETY: the text is NULL or a C string, valid until the next call of this thread.
    unsafe {
        let text = dlerror();
        (!text.is_null()).then(|| CStr::from_ptr(text).to_owned())
    }
}
