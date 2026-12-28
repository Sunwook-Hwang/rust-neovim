//! Native process options for Lua-owned streams and process handles.

pub use super::process::Options;
use super::{legacy, process::StdioData};
use crate::runtime_rs::uv::error::UvError;
use core::{
    ffi::{c_char, c_void},
    ptr,
};

pub use super::{legacy::disable_stdio_inheritance, process::Stdio};
pub type Exit = unsafe extern "C-unwind" fn(*mut c_void, i64, i32);
pub type SpawnOptions = Options<Exit>;

impl<E> Options<E> {
    pub fn for_lua(file: *const c_char, exit: E) -> Self {
        Self {
            exit,
            file,
            args: ptr::null(),
            env: ptr::null(),
            cwd: ptr::null(),
            flags: 0,
            stdio_count: 0,
            stdio: ptr::null_mut(),
            uid: 0,
            gid: 0,
        }
    }
}

impl Stdio {
    pub fn ignored() -> Self {
        Self {
            flags: 0,
            data: StdioData {
                stream: ptr::null_mut(),
            },
        }
    }
    pub fn inherited_fd(fd: i32) -> Self {
        Self {
            flags: 2,
            data: StdioData { fd },
        }
    }
    /// Builds a stdio entry for `stream` from the status code returned by `uv_fileno`.
    pub fn from_stream_status(index: usize, h: *mut c_void, fileno_status: i32) -> Self {
        const BAD_FD: i32 = if cfg!(windows) { -4083 } else { -9 };
        let flags = if fileno_status == UvError::INVALID.0 || fileno_status == BAD_FD {
            let mut flags = 1; // UV_CREATE_PIPE
            if index == 0 || index > 2 {
                flags |= 0x10;
            } // UV_READABLE_PIPE
            if index != 0 {
                flags |= 0x20;
            } // UV_WRITABLE_PIPE
            flags
        } else {
            4 // UV_INHERIT_STREAM
        };
        Self {
            flags,
            data: StdioData { stream: h },
        }
    }
}

/// Byte offset of `uv_handle_t.type` within `UV_HANDLE_FIELDS` (`data`, `loop`, `type`).
pub const HANDLE_TYPE_OFFSET: usize = 2 * core::mem::size_of::<*mut c_void>();
/// `UV_PROCESS` handle kind tag written before `uv_spawn` so userdata registration sees its type.
pub const UV_PROCESS_KIND: i32 = 10;

pub unsafe fn spawn<E>(loop_: *mut c_void, h: *mut c_void, options: &Options<E>) -> i32 {
    // SAFETY: the native options, argument pointers and streams remain live throughout the call.
    unsafe { legacy::spawn_process(loop_, h, (&raw const *options).cast()) }
}

pub fn kill(pid: i32, sig: i32) -> i32 {
    crate::runtime_rs::uv::native::helpers::uv_kill(pid, sig)
}

#[cfg(all(test, unix, target_pointer_width = "64"))]
#[test]
fn options_match_the_libuv_64_bit_unix_header() {
    use core::mem::{align_of, offset_of};
    assert_eq!(size_of::<Stdio>(), 16);
    assert_eq!(offset_of!(Stdio, data), 8);
    assert_eq!(size_of::<SpawnOptions>(), 64);
    assert_eq!(align_of::<SpawnOptions>(), 8);
    assert_eq!(
        [
            offset_of!(SpawnOptions, exit),
            offset_of!(SpawnOptions, file),
            offset_of!(SpawnOptions, args),
            offset_of!(SpawnOptions, env),
            offset_of!(SpawnOptions, cwd),
            offset_of!(SpawnOptions, flags),
            offset_of!(SpawnOptions, stdio_count),
            offset_of!(SpawnOptions, stdio),
            offset_of!(SpawnOptions, uid),
            offset_of!(SpawnOptions, gid),
        ],
        [0, 8, 16, 24, 32, 40, 44, 48, 56, 60]
    );
    assert_eq!(offset_of!(HandlePrefix, kind), 16);
}
