use core::ffi::{c_char, c_void};

#[repr(C)]
pub union StdioData {
    pub stream: *mut c_void,
    pub fd: i32,
}

#[repr(C)]
pub struct Stdio {
    pub flags: u32,
    pub data: StdioData,
}

#[repr(C)]
pub struct Options<Exit = unsafe extern "C" fn(*mut c_void, i64, i32)> {
    pub exit: Exit,
    pub file: *const c_char,
    pub args: *const *const c_char,
    pub env: *const *const c_char,
    pub cwd: *const c_char,
    pub flags: u32,
    pub stdio_count: i32,
    pub stdio: *mut Stdio,
    pub uid: crate::filesystem::operations::Owner,
    pub gid: crate::filesystem::operations::Owner,
}

pub(crate) fn teardown(_main_loop: *mut c_void) {}
