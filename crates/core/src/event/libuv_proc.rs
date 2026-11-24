//! Backend stdio/spawn and close/exit callbacks are direct Rust process paths.
#[path = "libuv_proc_retired.rs"]
pub(crate) mod retired;
pub(crate) use super::libuv_proc_host::native_host;
use super::{
    libuv_proc_host::{self, Host},
    loop_state::{read, write},
    proc_host, runtime, stream_host,
};
use crate::environment::reovim_os_free_fullenv;
use core::{ffi::c_void, ptr};
// Original stdio ABI plus immutable layout host.
#[allow(clippy::too_many_arguments)]
unsafe fn stdio(
    p: *mut c_void,
    index: i32,
    parent: *mut c_void,
    readable: bool,
    overlapped: bool,
    create: bool,
    to_close: *mut i32,
    _h: &Host,
) {
    unsafe {
        let slot = p
            .byte_add(libuv_proc_host::STDIO)
            .byte_add(index as usize * libuv_proc_host::STDIO_SIZE);
        if proc_host::WINDOWS && create {
            let mut flags = libuv_proc_host::CREATE_PIPE
                | if readable {
                    libuv_proc_host::READABLE
                } else {
                    libuv_proc_host::WRITABLE
                };
            if overlapped {
                flags |= libuv_proc_host::OVERLAPPED_PIPE | libuv_proc_host::READABLE;
            }
            write(slot, libuv_proc_host::STDIO_FLAGS, flags);
            write(slot, libuv_proc_host::STDIO_DATA, parent);
            return;
        }
        let child_flags = if proc_host::WINDOWS && readable && overlapped {
            libuv_proc_host::NONBLOCK as i32
        } else {
            0
        };
        let mut pair = [-1i32; 2];
        crate::ffi::libuv::uv_pipe(
            pair.as_mut_ptr(),
            if readable {
                child_flags
            } else {
                libuv_proc_host::NONBLOCK as i32
            },
            if readable {
                libuv_proc_host::NONBLOCK as i32
            } else {
                child_flags
            },
        );
        let child = pair[usize::from(!readable)];
        let parent_fd = pair[usize::from(readable)];
        write(
            slot,
            libuv_proc_host::STDIO_FLAGS,
            libuv_proc_host::INHERIT_FD,
        );
        write(slot, libuv_proc_host::STDIO_DATA, child);
        *to_close.add(index as usize) = child;
        stream_host::uv_pipe_open(parent, parent_fd);
    }
}
pub(crate) unsafe fn spawn(p: *mut c_void, h: &Host) -> i32 {
    unsafe {
        let options = p.byte_add(libuv_proc_host::OPTIONS);
        let exepath = read::<*mut c_void>(p, libuv_proc_host::PROC_EXEPATH);
        let argv = read::<*mut *mut c_void>(p, crate::event::proc_host::ARGV);
        write(
            options,
            libuv_proc_host::OPTION_FILE,
            if exepath.is_null() { *argv } else { exepath },
        );
        write(options, libuv_proc_host::OPTION_ARGS, argv);
        let mut flags = libuv_proc_host::HIDE;
        if proc_host::WINDOWS {
            if libuv_proc_host::reovim_libuv_is_cmd(*argv) {
                flags |= libuv_proc_host::VERBATIM;
            }
            if read::<bool>(p, proc_host::DETACH) {
                flags |= libuv_proc_host::DETACHED;
            }
        } else {
            flags |= libuv_proc_host::DETACHED;
        }
        write(options, libuv_proc_host::OPTION_FLAGS, flags);
        write(
            options,
            libuv_proc_host::OPTION_EXIT,
            exit_native as unsafe extern "C" fn(*mut c_void, i64, i32),
        );
        write(
            options,
            libuv_proc_host::OPTION_CWD,
            read::<*mut c_void>(p, libuv_proc_host::PROC_CWD),
        );
        write(
            options,
            libuv_proc_host::OPTION_STDIO,
            p.byte_add(libuv_proc_host::STDIO),
        );
        write(options, libuv_proc_host::OPTION_COUNT, 3i32);
        for i in 0..3 {
            write(
                p.byte_add(libuv_proc_host::STDIO + i * libuv_proc_host::STDIO_SIZE),
                libuv_proc_host::STDIO_FLAGS,
                libuv_proc_host::IGNORE,
            );
        }
        if *libuv_proc_host::libuv_proc_hf::forward_stdin() {
            write(options, libuv_proc_host::OPTION_COUNT, 4i32);
            let slot = p.byte_add(libuv_proc_host::STDIO + 3 * libuv_proc_host::STDIO_SIZE);
            write(slot, libuv_proc_host::STDIO_DATA, 0i32);
            write(
                slot,
                libuv_proc_host::STDIO_FLAGS,
                libuv_proc_host::INHERIT_FD,
            );
        }
        let handle = p.byte_add(proc_host::UV_PROCESS);
        write(handle, runtime::HANDLE_DATA, p);
        let env = read::<*mut c_void>(p, libuv_proc_host::PROC_ENV);
        write(
            options,
            libuv_proc_host::OPTION_ENV,
            if env.is_null() {
                ptr::null_mut()
            } else {
                libuv_proc_host::reovim_libuv_to_env(env)
            },
        );
        let mut to_close = [-1i32; 3];
        let overlapped = read::<bool>(p, libuv_proc_host::OVERLAPPED);
        let noinherit = read::<bool>(p, libuv_proc_host::NOINHERIT);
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
                    h,
                );
            } else if index == 2 && read::<bool>(p, proc_host::FWD_ERR) {
                let slot = p.byte_add(libuv_proc_host::STDIO + 2 * libuv_proc_host::STDIO_SIZE);
                write(
                    slot,
                    libuv_proc_host::STDIO_FLAGS,
                    libuv_proc_host::INHERIT_FD,
                );
                write(slot, libuv_proc_host::STDIO_DATA, 2i32);
            }
        }
        let loop_ = read::<*mut c_void>(p, crate::event::proc_host::LOOP);
        let status = libuv_proc_host::uv_spawn(loop_.byte_add(runtime::LOOP_UV), handle, options);
        if status != 0 {
            let env = read::<*mut c_void>(options, libuv_proc_host::OPTION_ENV);
            if !env.is_null() {
                reovim_os_free_fullenv(env.cast());
            }
        } else {
            write(
                p,
                crate::event::proc_host::PID,
                read::<i32>(handle, libuv_proc_host::HANDLE_PID),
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
pub(crate) unsafe fn close(p: *mut c_void, _h: &Host) {
    unsafe {
        runtime::uv_close(p.byte_add(proc_host::UV_PROCESS), Some(close_native));
    }
}
unsafe fn close_callback(handle: *mut c_void, _h: &Host) {
    unsafe {
        let p = read::<*mut c_void>(handle, runtime::HANDLE_DATA);
        if let Some(callback) = read::<Option<unsafe extern "C" fn(*mut c_void)>>(
            p,
            crate::event::proc_host::INTERNAL_CLOSE_CB,
        ) {
            callback(p);
        }
        let env = read::<*mut c_void>(
            p.byte_add(libuv_proc_host::OPTIONS),
            libuv_proc_host::OPTION_ENV,
        );
        if !env.is_null() {
            reovim_os_free_fullenv(env.cast());
        }
    }
}
unsafe fn exit_callback(handle: *mut c_void, status: i64, mut signal: i32, _h: &Host) {
    unsafe {
        let p = read::<*mut c_void>(handle, runtime::HANDLE_DATA);
        if proc_host::WINDOWS {
            signal = read::<u8>(p, crate::event::proc_host::EXIT_SIGNAL) as i32;
        }
        write(
            p,
            proc_host::STATUS,
            if signal != 0 {
                128i32.wrapping_add(signal)
            } else {
                status as i32
            },
        );
        let callback =
            read::<unsafe extern "C" fn(*mut c_void)>(p, crate::event::proc_host::INTERNAL_EXIT_CB);
        callback(p);
    }
}
pub(crate) unsafe fn init_proc_object(
    out: *mut c_void,
    loop_: *mut c_void,
    data: *mut c_void,
    size: usize,
    kind: i32,
    _ph: &super::proc_host::Host,
) {
    unsafe {
        ptr::write_bytes(out.cast::<u8>(), 0, size);
        write(out, proc_host::KIND, kind);
        write(out, crate::event::proc_host::DATA, data);
        write(out, crate::event::proc_host::LOOP, loop_);
        write(out, proc_host::STATUS, -1i32);
        write(
            out.byte_add(crate::event::proc_host::OUT),
            stream_host::FD,
            1i32,
        );
        write(
            out.byte_add(crate::event::proc_host::ERR),
            stream_host::FD,
            2i32,
        );
    }
}
unsafe fn init(out: *mut c_void, loop_: *mut c_void, data: *mut c_void, _h: &Host) {
    unsafe {
        init_proc_object(
            out,
            loop_,
            data,
            libuv_proc_host::OBJECT_SIZE,
            proc_host::UV_KIND,
            &*libuv_proc_host::libuv_proc_hf::proc(),
        )
    }
}
unsafe extern "C" fn close_native(handle: *mut c_void) {
    unsafe {
        close_callback(handle, native_host());
    }
}
unsafe extern "C" fn exit_native(handle: *mut c_void, status: i64, signal: i32) {
    unsafe {
        exit_callback(handle, status, signal, native_host());
    }
}
macro_rules! export{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native backend/layout, environment and process callback lifetime match the static descriptor.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*h:*const Host)->$ret{unsafe{$kernel($($arg,)*&*h)}}
}}
macro_rules! internal{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native backend/layout, environment and process callback lifetime match the static descriptor.
 pub unsafe extern "C" fn $name($($arg:$ty,)*h:*const Host)->$ret{unsafe{$kernel($($arg,)*&*h)}}
}}
export!(reovim_event_libuv_proc_libuv_proc_stdio,stdio,(p:*mut c_void,index:i32,parent:*mut c_void,readable:bool,overlapped:bool,create:bool,to_close:*mut i32)->());
internal!(reovim_event_libuv_proc_libuv_proc_spawn,spawn,(p:*mut c_void)->i32);
internal!(reovim_event_libuv_proc_libuv_proc_close,close,(p:*mut c_void)->());
internal!(reovim_event_libuv_proc_init,init,(out:*mut c_void,loop_:*mut c_void,data:*mut c_void)->());
