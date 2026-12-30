//! Shared libraries (`uv_dlopen`, `uv_dlsym`, `uv_dlclose`), with the error texts of the system.

#[cfg(unix)]
pub use crate::ffi::libc_ext::DynamicLibrary;
