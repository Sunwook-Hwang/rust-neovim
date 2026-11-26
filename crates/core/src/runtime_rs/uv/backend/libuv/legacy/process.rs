//! Layout adapter for the embedded process, options and stdio in an editor LibuvProc.

use super::{make_pipe, open_pipe, raw_loop, set_handle_data, spawn_process};
use crate::{
    environment::reovim_os_free_fullenv,
    event::{
        libuv_proc_host,
        loop_state::{read, write},
        proc_host, stream_host,
    },
};
use core::{ffi::c_void, ptr};

const OVERLAPPED: usize = 1442;
const NOINHERIT: usize = 1444;
const OPTIONS: usize = 1592;
const STDIO: usize = 1656;
const STDIO_SIZE: usize = 16;
const STDIO_FLAGS: usize = 0;
const STDIO_DATA: usize = 8;
const OPTION_FILE: usize = 8;
const OPTION_ARGS: usize = 16;
const OPTION_FLAGS: usize = 40;
const OPTION_EXIT: usize = 0;
const OPTION_CWD: usize = 32;
const OPTION_STDIO: usize = 48;
const OPTION_COUNT: usize = 44;
const OPTION_ENV: usize = 24;
const HANDLE_PID: usize = 104;
const HIDE: u32 = 16;
const VERBATIM: u32 = 4;
const DETACHED: u32 = 8;
const CREATE_PIPE: u32 = 1;
const READABLE: u32 = 16;
const WRITABLE: u32 = 32;
const OVERLAPPED_PIPE: u32 = 64;
const NONBLOCK: u32 = 64;
const INHERIT_FD: u32 = 2;
const IGNORE: u32 = 0;

pub(crate) unsafe fn process_slot(process: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides an editor LibuvProc with an inline native process handle.
    unsafe { process.byte_add(1456) }
}

pub(crate) unsafe fn process_env(process: *mut c_void) -> *mut *mut c_void {
    // SAFETY: the caller owns initialized process options with a synchronous native env array.
    unsafe { read(process.byte_add(OPTIONS), OPTION_ENV) }
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn stdio(
    p: *mut c_void,
    index: i32,
    parent: *mut c_void,
    readable: bool,
    overlapped: bool,
    create: bool,
    to_close: *mut i32,
) {
    // SAFETY: The caller owns the editor process and the associated native storage.
    unsafe {
        let slot = p.byte_add(STDIO).byte_add(index as usize * STDIO_SIZE);
        if proc_host::WINDOWS && create {
            let mut flags = CREATE_PIPE | if readable { READABLE } else { WRITABLE };
            if overlapped {
                flags |= OVERLAPPED_PIPE | READABLE;
            }
            write(slot, STDIO_FLAGS, flags);
            write(slot, STDIO_DATA, parent);
            return;
        }
        let child_flags = if proc_host::WINDOWS && readable && overlapped {
            NONBLOCK as i32
        } else {
            0
        };
        let mut pair = [-1i32; 2];
        make_pipe(
            pair.as_mut_ptr(),
            if readable {
                child_flags
            } else {
                NONBLOCK as i32
            },
            if readable {
                NONBLOCK as i32
            } else {
                child_flags
            },
        );
        let child = pair[usize::from(!readable)];
        let parent_fd = pair[usize::from(readable)];
        write(slot, STDIO_FLAGS, INHERIT_FD);
        write(slot, STDIO_DATA, child);
        *to_close.add(index as usize) = child;
        open_pipe(parent, parent_fd);
    }
}
pub(crate) unsafe fn spawn(
    p: *mut c_void,
    on_exit: unsafe extern "C" fn(*mut c_void, i64, i32),
) -> i32 {
    // SAFETY: The caller owns the editor process and the associated native storage.
    unsafe {
        let options = p.byte_add(OPTIONS);
        let exepath = read::<*mut c_void>(p, libuv_proc_host::PROC_EXEPATH);
        let argv = read::<*mut *mut c_void>(p, crate::event::proc_host::ARGV);
        write(
            options,
            OPTION_FILE,
            if exepath.is_null() { *argv } else { exepath },
        );
        write(options, OPTION_ARGS, argv);
        let mut flags = HIDE;
        if proc_host::WINDOWS {
            if libuv_proc_host::reovim_libuv_is_cmd(*argv) {
                flags |= VERBATIM;
            }
            if read::<bool>(p, proc_host::DETACH) {
                flags |= DETACHED;
            }
        } else {
            flags |= DETACHED;
        }
        write(options, OPTION_FLAGS, flags);
        write(options, OPTION_EXIT, on_exit);
        write(
            options,
            OPTION_CWD,
            read::<*mut c_void>(p, libuv_proc_host::PROC_CWD),
        );
        write(options, OPTION_STDIO, p.byte_add(STDIO));
        write(options, OPTION_COUNT, 3i32);
        for i in 0..3 {
            write(p.byte_add(STDIO + i * STDIO_SIZE), STDIO_FLAGS, IGNORE);
        }
        if *libuv_proc_host::libuv_proc_hf::forward_stdin() {
            write(options, OPTION_COUNT, 4i32);
            let slot = p.byte_add(STDIO + 3 * STDIO_SIZE);
            write(slot, STDIO_DATA, 0i32);
            write(slot, STDIO_FLAGS, INHERIT_FD);
        }
        let handle = process_slot(p);
        set_handle_data(handle, p);
        let env = read::<*mut c_void>(p, libuv_proc_host::PROC_ENV);
        write(
            options,
            OPTION_ENV,
            if env.is_null() {
                ptr::null_mut()
            } else {
                libuv_proc_host::reovim_libuv_to_env(env)
            },
        );
        let mut to_close = [-1i32; 3];
        let overlapped = read::<bool>(p, OVERLAPPED);
        let noinherit = read::<bool>(p, NOINHERIT);
        for (index, offset, readable, create) in [
            (0, crate::event::proc_host::INPUT, true, noinherit),
            (1, crate::event::proc_host::OUT, false, true),
            (2, crate::event::proc_host::ERR, false, noinherit),
        ] {
            let s = p.byte_add(offset);
            if !read::<bool>(s, stream_host::CLOSED) {
                stdio(
                    p,
                    index,
                    s.byte_add(stream_host::UV),
                    readable,
                    overlapped,
                    create,
                    to_close.as_mut_ptr(),
                );
            } else if index == 2 && read::<bool>(p, proc_host::FWD_ERR) {
                let slot = p.byte_add(STDIO + 2 * STDIO_SIZE);
                write(slot, STDIO_FLAGS, INHERIT_FD);
                write(slot, STDIO_DATA, 2i32);
            }
        }
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        let status = spawn_process(raw_loop(loop_), handle, options);
        if status != 0 {
            let env = read::<*mut c_void>(options, OPTION_ENV);
            if !env.is_null() {
                reovim_os_free_fullenv(env.cast());
            }
        } else {
            write(
                p,
                crate::event::proc_host::PID,
                read::<i32>(handle, HANDLE_PID),
            );
        }
        for fd in to_close {
            if fd >= 0 {
                crate::ffi::libc_ext::close(fd);
            }
        }
        status
    }
}
