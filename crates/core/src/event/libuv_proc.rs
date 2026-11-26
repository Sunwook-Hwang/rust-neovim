//! Backend stdio/spawn and close/exit callbacks are direct Rust process paths.
#[path = "libuv_proc_retired.rs"]
pub(crate) mod retired;
pub(crate) use super::libuv_proc_host::native_host;
use super::{
    libuv_proc_host::{self, Host},
    loop_state::{read, write},
    proc_host, stream_host,
};
use crate::environment::reovim_os_free_fullenv;
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, ptr};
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
    // SAFETY: The existing editor process ABI supplies the storage, stream and fd array.
    unsafe { legacy::stdio(p, index, parent, readable, overlapped, create, to_close) }
}

pub(crate) unsafe fn spawn(p: *mut c_void, _h: &Host) -> i32 {
    // SAFETY: The editor still owns the LibuvProc across spawn and the exit callback.
    unsafe { legacy::spawn(p, legacy::process_exited) }
}
pub(crate) unsafe fn close(p: *mut c_void, _h: &Host) {
    unsafe {
        legacy::close_handle(legacy::process_slot(p), Some(legacy::process_closed));
    }
}
unsafe fn close_callback(handle: *mut c_void, _h: &Host) {
    unsafe {
        let p = legacy::handle_data(handle);
        if let Some(callback) = read::<Option<unsafe extern "C" fn(*mut c_void)>>(
            p,
            crate::event::proc_host::INTERNAL_CLOSE_CB,
        ) {
            callback(p);
        }
        let env = legacy::process_env(p);
        if !env.is_null() {
            reovim_os_free_fullenv(env.cast());
        }
    }
}
unsafe fn exit_callback(handle: *mut c_void, status: i64, mut signal: i32, _h: &Host) {
    unsafe {
        let p = legacy::handle_data(handle);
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
pub(crate) unsafe fn handle_process_closed(handle: *mut c_void) {
    unsafe {
        close_callback(handle, native_host());
    }
}
pub(crate) unsafe fn handle_process_exited(handle: *mut c_void, status: i64, signal: i32) {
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
