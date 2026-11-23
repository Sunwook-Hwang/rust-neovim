//! Backend stdio/spawn and close/exit callbacks are direct Rust process paths.
#[path = "libuv_proc_retired.rs"]
pub(crate) mod retired;
pub(crate) use super::libuv_proc_host::native_host;
use super::{
    libuv_proc_host::{self, Host},
    loop_state::{read, write},
    runtime, stream_host,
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
    h: &Host,
) {
    unsafe {
        let ph = &*h.proc;
        let slot = p.byte_add(h.stdio).byte_add(index as usize * h.stdio_size);
        if ph.windows && create {
            let mut flags = h.create_pipe | if readable { h.readable } else { h.writable };
            if overlapped {
                flags |= h.overlapped_pipe | h.readable;
            }
            write(slot, h.stdio_flags, flags);
            write(slot, h.stdio_data, parent);
            return;
        }
        let child_flags = if ph.windows && readable && overlapped {
            h.nonblock as i32
        } else {
            0
        };
        let mut pair = [-1i32; 2];
        (h.pipe)(
            pair.as_mut_ptr(),
            if readable {
                child_flags
            } else {
                h.nonblock as i32
            },
            if readable {
                h.nonblock as i32
            } else {
                child_flags
            },
        );
        let child = pair[usize::from(!readable)];
        let parent_fd = pair[usize::from(readable)];
        write(slot, h.stdio_flags, h.inherit_fd);
        write(slot, h.stdio_data, child);
        *to_close.add(index as usize) = child;
        stream_host::uv_pipe_open(parent, parent_fd);
    }
}
pub(crate) unsafe fn spawn(p: *mut c_void, h: &Host) -> i32 {
    unsafe {
        let ph = &*h.proc;
        let sh = &*(*ph.read).stream;
        let r = &*sh.runtime;
        let options = p.byte_add(h.options);
        let exepath = read::<*mut c_void>(p, h.proc_exepath);
        let argv = read::<*mut *mut c_void>(p, ph.argv);
        write(
            options,
            h.option_file,
            if exepath.is_null() { *argv } else { exepath },
        );
        write(options, h.option_args, argv);
        let mut flags = h.hide;
        if ph.windows {
            if (h.is_cmd)(*argv) {
                flags |= h.verbatim;
            }
            if read::<bool>(p, ph.detach) {
                flags |= h.detached;
            }
        } else {
            flags |= h.detached;
        }
        write(options, h.option_flags, flags);
        write(
            options,
            h.option_exit,
            exit_native as unsafe extern "C" fn(*mut c_void, i64, i32),
        );
        write(options, h.option_cwd, read::<*mut c_void>(p, h.proc_cwd));
        write(options, h.option_stdio, p.byte_add(h.stdio));
        write(options, h.option_count, 3i32);
        for i in 0..3 {
            write(
                p.byte_add(h.stdio + i * h.stdio_size),
                h.stdio_flags,
                h.ignore,
            );
        }
        if *h.forward_stdin {
            write(options, h.option_count, 4i32);
            let slot = p.byte_add(h.stdio + 3 * h.stdio_size);
            write(slot, h.stdio_data, 0i32);
            write(slot, h.stdio_flags, h.inherit_fd);
        }
        let handle = p.byte_add(ph.uv_process);
        write(handle, r.handle_data, p);
        let env = read::<*mut c_void>(p, h.proc_env);
        write(
            options,
            h.option_env,
            if env.is_null() {
                ptr::null_mut()
            } else {
                (h.to_env)(env)
            },
        );
        let mut to_close = [-1i32; 3];
        let overlapped = read::<bool>(p, h.overlapped);
        let noinherit = read::<bool>(p, h.noinherit);
        for (index, offset, readable, create) in [
            (0, ph.input, true, noinherit),
            (1, ph.out, false, true),
            (2, ph.err, false, noinherit),
        ] {
            let s = p.byte_add(offset);
            if !read::<bool>(s, sh.closed) {
                stdio(
                    p,
                    index,
                    s.byte_add(sh.uv),
                    readable,
                    overlapped,
                    create,
                    to_close.as_mut_ptr(),
                    h,
                );
            } else if index == 2 && read::<bool>(p, ph.fwd_err) {
                let slot = p.byte_add(h.stdio + 2 * h.stdio_size);
                write(slot, h.stdio_flags, h.inherit_fd);
                write(slot, h.stdio_data, 2i32);
            }
        }
        let loop_ = read::<*mut c_void>(p, ph.loop_);
        let status = libuv_proc_host::uv_spawn(loop_.byte_add(r.loop_uv), handle, options);
        if status != 0 {
            (h.log_failure)(p, status);
            let env = read::<*mut c_void>(options, h.option_env);
            if !env.is_null() {
                reovim_os_free_fullenv(env.cast());
            }
        } else {
            write(p, ph.pid, read::<i32>(handle, h.handle_pid));
        }
        for fd in to_close {
            if fd >= 0 {
                (h.close_fd)(fd);
            }
        }
        status
    }
}
pub(crate) unsafe fn close(p: *mut c_void, h: &Host) {
    unsafe {
        let ph = &*h.proc;
        runtime::uv_close(p.byte_add(ph.uv_process), Some(close_native));
    }
}
unsafe fn close_callback(handle: *mut c_void, h: &Host) {
    unsafe {
        let ph = &*h.proc;
        let p = read::<*mut c_void>(handle, (*(*(*ph.read).stream).runtime).handle_data);
        if let Some(callback) =
            read::<Option<unsafe extern "C" fn(*mut c_void)>>(p, ph.internal_close_cb)
        {
            callback(p);
        }
        let env = read::<*mut c_void>(p.byte_add(h.options), h.option_env);
        if !env.is_null() {
            reovim_os_free_fullenv(env.cast());
        }
    }
}
unsafe fn exit_callback(handle: *mut c_void, status: i64, mut signal: i32, h: &Host) {
    unsafe {
        let ph = &*h.proc;
        let p = read::<*mut c_void>(handle, (*(*(*ph.read).stream).runtime).handle_data);
        if ph.windows {
            signal = read::<u8>(p, ph.exit_signal) as i32;
        }
        write(
            p,
            ph.status,
            if signal != 0 {
                128i32.wrapping_add(signal)
            } else {
                status as i32
            },
        );
        let callback = read::<unsafe extern "C" fn(*mut c_void)>(p, ph.internal_exit_cb);
        callback(p);
    }
}
pub(crate) unsafe fn init_proc_object(
    out: *mut c_void,
    loop_: *mut c_void,
    data: *mut c_void,
    size: usize,
    kind: i32,
    ph: &super::proc_host::Host,
) {
    unsafe {
        let sh = &*(*ph.read).stream;
        ptr::write_bytes(out.cast::<u8>(), 0, size);
        write(out, ph.kind, kind);
        write(out, ph.data, data);
        write(out, ph.loop_, loop_);
        write(out, ph.status, -1i32);
        write(out.byte_add(ph.out), sh.fd, 1i32);
        write(out.byte_add(ph.err), sh.fd, 2i32);
    }
}
unsafe fn init(out: *mut c_void, loop_: *mut c_void, data: *mut c_void, h: &Host) {
    unsafe { init_proc_object(out, loop_, data, h.object_size, (*h.proc).uv_kind, &*h.proc) }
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
export!(reovim_event_libuv_proc_libuv_proc_stdio,stdio,(p:*mut c_void,index:i32,parent:*mut c_void,readable:bool,overlapped:bool,create:bool,to_close:*mut i32)->());
export!(reovim_event_libuv_proc_libuv_proc_spawn,spawn,(p:*mut c_void)->i32);
export!(reovim_event_libuv_proc_libuv_proc_close,close,(p:*mut c_void)->());
export!(reovim_event_libuv_proc_close_cb,close_callback,(handle:*mut c_void)->());
export!(reovim_event_libuv_proc_exit_cb,exit_callback,(handle:*mut c_void,status:i64,signal:i32)->());
export!(reovim_event_libuv_proc_init,init,(out:*mut c_void,loop_:*mut c_void,data:*mut c_void)->());
