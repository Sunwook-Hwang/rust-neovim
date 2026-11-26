//! Native process options for Lua-owned streams and process handles.

use super::{
    legacy, luv_handle,
    process::{Options, StdioData},
};
use crate::ffi::libuv as uv;
use crate::runtime_rs::uv::error::UvError;
use core::{
    ffi::{c_char, c_void},
    ptr,
};

pub(crate) use super::{legacy::disable_stdio_inheritance, process::Stdio};
pub(crate) type Exit = unsafe extern "C-unwind" fn(*mut c_void, i64, i32);
pub(crate) type SpawnOptions = Options<Exit>;

impl Options<Exit> {
    pub(crate) fn for_lua(file: *const c_char, exit: Exit) -> Self {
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
    pub(crate) fn ignored() -> Self {
        Self {
            flags: 0,
            data: StdioData {
                stream: ptr::null_mut(),
            },
        }
    }
    pub(crate) fn inherited_fd(fd: i32) -> Self {
        Self {
            flags: 2,
            data: StdioData { fd },
        }
    }
    pub(crate) unsafe fn from_stream(index: usize, h: *mut c_void) -> Self {
        const BAD_FD: i32 = if cfg!(windows) { -4083 } else { -9 };
        // SAFETY: the caller supplies a live concrete TCP, TTY, or pipe handle.
        let flags = match unsafe { luv_handle::fileno(h) } {
            Err(status) if status == UvError::INVALID.0 || status == BAD_FD => {
                let mut flags = 1; // UV_CREATE_PIPE
                if index == 0 || index > 2 {
                    flags |= 0x10;
                } // UV_READABLE_PIPE
                if index != 0 {
                    flags |= 0x20;
                } // UV_WRITABLE_PIPE
                flags
            }
            _ => 4, // UV_INHERIT_STREAM
        };
        Self {
            flags,
            data: StdioData { stream: h },
        }
    }
}

#[repr(C)]
struct HandlePrefix {
    data: *mut c_void,
    loop_: *mut c_void,
    kind: i32,
}

pub(crate) unsafe fn prepare(h: *mut c_void) {
    // SAFETY: alloc supplied uv_process_t storage, which starts with UV_HANDLE_FIELDS.
    // The process type must be visible when its userdata is registered before uv_spawn.
    unsafe { (&raw mut (*h.cast::<HandlePrefix>()).kind).write(10) };
}

pub(crate) unsafe fn spawn(loop_: *mut c_void, h: *mut c_void, options: &SpawnOptions) -> i32 {
    // SAFETY: the native options, argument pointers and streams remain live throughout the call.
    unsafe { legacy::spawn_process(loop_, h, (&raw const *options).cast()) }
}

pub(crate) unsafe fn pid(h: *mut c_void) -> i32 {
    // SAFETY: h is a process initialized by uv_spawn.
    unsafe { uv::uv_process_get_pid(h) }
}

pub(crate) unsafe fn kill_process(h: *mut c_void, sig: i32) -> i32 {
    // SAFETY: h is a validated process handle on its owning loop.
    unsafe { uv::uv_process_kill(h, sig) }
}

pub(crate) fn kill(pid: i32, sig: i32) -> i32 {
    // SAFETY: libuv validates the scalar pid and signal number.
    unsafe { uv::uv_kill(pid, sig) }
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
