//! Stream initialization and close sequencing share one Rust owner.
use super::{
    loop_state::{read, write},
    stream_host::{self, Host, native_host},
};
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, ptr};
type Callback = unsafe extern "C" fn(*mut c_void, *mut c_void);
pub(crate) unsafe fn init(
    loop_: *mut c_void,
    s: *mut c_void,
    fd: i32,
    uvstream: *mut c_void,
    _h: &Host,
) {
    unsafe {
        assert!(if uvstream.is_null() {
            fd >= 0 && !loop_.is_null()
        } else {
            fd < 0 && loop_.is_null()
        });
        write(s, stream_host::UVSTREAM, uvstream);
        if fd >= 0 {
            let kind = legacy::guess_handle(fd);
            write(s, stream_host::FD, fd);
            let uv = s.byte_add(stream_host::UV);
            if kind == stream_host::FILE_TYPE {
                legacy::init_idle(legacy::raw_loop(loop_), uv);
                legacy::set_handle_data(uv, s);
            } else if stream_host::WINDOWS && kind == stream_host::TTY_TYPE {
                write(s, stream_host::UVSTREAM, uv);
            } else {
                assert!(kind == stream_host::PIPE_TYPE || kind == stream_host::TTY_TYPE);
                legacy::init_pipe(legacy::raw_loop(loop_), uv, 0);
                legacy::open_pipe(uv, fd);
                write(s, stream_host::UVSTREAM, uv);
            }
        }
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if !uv.is_null() {
            legacy::set_handle_data(uv, s);
        }
        write(s, stream_host::FPOS, 0i64);
        write(s, stream_host::INTERNAL_DATA, ptr::null_mut::<c_void>());
        for offset in [
            stream_host::CURMEM,
            stream_host::MAXMEM,
            stream_host::PENDING_REQS,
        ] {
            write(s, offset, 0usize);
        }
        // cb_data, before_close_cb and close_cb_data intentionally retain Native initialization semantics.
        write(
            s,
            stream_host::WRITE_CB,
            None::<unsafe extern "C" fn(*mut c_void, *mut c_void, i32)>,
        );
        write(s, stream_host::CLOSE_CB, None::<Callback>);
        write(s, stream_host::INTERNAL_CLOSE_CB, None::<Callback>);
        write(s, stream_host::CLOSED, false);
        write(s, stream_host::EVENTS, ptr::null_mut::<c_void>());
    }
}
pub(crate) unsafe fn may_close(s: *mut c_void, h: &Host) {
    unsafe {
        if read::<bool>(s, stream_host::CLOSED) {
            return;
        }
        write(s, stream_host::CLOSED, true);
        if read::<usize>(s, stream_host::PENDING_REQS) == 0 {
            close_handle(s, h);
        }
    }
}
pub(crate) unsafe fn close_handle(s: *mut c_void, _h: &Host) {
    unsafe {
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        let handle = if uv.is_null() {
            s.byte_add(stream_host::UV)
        } else {
            let size = legacy::pending_write_bytes(uv);
            if size > 0 {
                super::libuv_proc::retired::reovim_stream_log_unwritten(
                    s,
                    legacy::pending_write_bytes(uv),
                );
            }
            uv
        };
        if let Some(callback) = read::<Option<Callback>>(s, stream_host::BEFORE_CLOSE_CB) {
            write(
                s,
                stream_host::PENDING_REQS,
                read::<usize>(s, stream_host::PENDING_REQS).wrapping_add(1),
            );
            callback(s, read(s, stream_host::CLOSE_CB_DATA));
            write(
                s,
                stream_host::PENDING_REQS,
                read::<usize>(s, stream_host::PENDING_REQS).wrapping_sub(1),
            );
        }
        if legacy::handle_is_closing(handle) == 0 {
            legacy::close_handle(handle, Some(legacy::stream_closed));
        }
    }
}
unsafe fn close_callback(handle: *mut c_void, _h: &Host) {
    unsafe {
        let s = legacy::handle_data(handle);
        if !s.is_null() {
            if let Some(callback) = read::<Option<Callback>>(s, stream_host::CLOSE_CB) {
                callback(s, read(s, stream_host::CLOSE_CB_DATA));
            }
            // Re-read after the public callback: it may change the internal callback/data.
            if let Some(callback) = read::<Option<Callback>>(s, stream_host::INTERNAL_CLOSE_CB) {
                callback(s, read(s, stream_host::INTERNAL_DATA));
            }
        }
    }
}
pub(crate) unsafe fn handle_stream_closed(handle: *mut c_void) {
    unsafe {
        close_callback(handle, native_host());
    }
}
pub(crate) unsafe fn set_blocking(fd: i32, blocking: bool) -> i32 {
    // SAFETY: the stream caller retains the existing descriptor ownership contract.
    unsafe { legacy::set_blocking(fd, blocking) }
}

/// # Safety
/// Retains Neovim's C `stream_set_blocking` entry point contract.
#[unsafe(export_name = "stream_set_blocking")]
pub unsafe extern "C" fn entry_stream_set_blocking(fd: i32, blocking: bool) -> i32 {
    unsafe { set_blocking(fd, blocking) }
}

macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) {
            unsafe { $kernel($($arg,)* &*h) }
        }
        /// # Safety
        /// Retains Neovim's C stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        /// # Safety
        /// Retains Neovim's C stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
}
export!(entry "stream_init", entry_stream_init, init, (loop_: *mut c_void, s: *mut c_void, fd: i32, uvstream: *mut c_void));
export!(entry "stream_may_close", entry_stream_may_close, reovim_event_stream_stream_may_close, may_close, (s: *mut c_void));
export!(entry "stream_close_handle", entry_stream_close_handle, close_handle, (s: *mut c_void));
