//! Centralized Windows API (`kernel32`) external C bindings.

#[cfg(windows)]
use core::ffi::c_void;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    #[cfg(windows)]
    pub fn CloseHandle(handle: *mut c_void) -> i32;
    #[cfg(windows)]
    pub fn DebugBreakProcess(process: *mut c_void) -> i32;
    #[cfg(windows)]
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
}
