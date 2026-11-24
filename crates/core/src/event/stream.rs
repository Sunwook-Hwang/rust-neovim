//! Stream initialization and close sequencing share one Rust owner.
use super::{
    loop_state::{read, write},
    runtime,
    stream_host::{self, Host, native_host},
};
use core::{ffi::c_void, ptr};
type Callback = unsafe extern "C" fn(*mut c_void, *mut c_void);
pub(crate) unsafe fn init(
    loop_: *mut c_void,
    s: *mut c_void,
    fd: i32,
    uvstream: *mut c_void,
    h: &Host,
) {
    unsafe {
        assert!(if uvstream.is_null() {
            fd >= 0 && !loop_.is_null()
        } else {
            fd < 0 && loop_.is_null()
        });
        let r = &*h.runtime;
        write(s, stream_host::UVSTREAM, uvstream);
        if fd >= 0 {
            let kind = stream_host::uv_guess_handle(fd);
            write(s, h.fd, fd);
            let uv = s.byte_add(h.uv);
            if kind == stream_host::FILE_TYPE {
                stream_host::uv_idle_init(loop_.byte_add(r.loop_uv), uv);
                write(uv, r.handle_data, s);
            } else if h.windows && kind == stream_host::TTY_TYPE {
                (h.tty_init)(loop_.byte_add(r.loop_uv), s, fd);
                write(s, stream_host::UVSTREAM, uv);
            } else {
                assert!(kind == stream_host::PIPE_TYPE || kind == stream_host::TTY_TYPE);
                stream_host::uv_pipe_init(loop_.byte_add(r.loop_uv), uv, 0);
                stream_host::uv_pipe_open(uv, fd);
                write(s, stream_host::UVSTREAM, uv);
            }
        }
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if !uv.is_null() {
            write(uv, r.handle_data, s);
        }
        write(s, stream_host::FPOS, 0i64);
        write(s, h.internal_data, ptr::null_mut::<c_void>());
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
        write(s, h.internal_close_cb, None::<Callback>);
        write(s, h.closed, false);
        write(s, stream_host::EVENTS, ptr::null_mut::<c_void>());
    }
}
pub(crate) unsafe fn may_close(s: *mut c_void, h: &Host) {
    unsafe {
        if read::<bool>(s, h.closed) {
            return;
        }
        (h.log_closing)(s);
        write(s, h.closed, true);
        if h.windows && stream_host::uv_guess_handle(read(s, h.fd)) == stream_host::TTY_TYPE {
            (h.tty_restore)(s);
        }
        if read::<usize>(s, stream_host::PENDING_REQS) == 0 {
            close_handle(s, h);
        }
    }
}
pub(crate) unsafe fn close_handle(s: *mut c_void, h: &Host) {
    unsafe {
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        let handle = if uv.is_null() {
            s.byte_add(h.uv)
        } else {
            let size = stream_host::uv_stream_get_write_queue_size(uv);
            if size > 0 {
                (h.log_unwritten)(s, stream_host::uv_stream_get_write_queue_size(uv));
            }
            uv
        };
        if let Some(callback) = read::<Option<Callback>>(s, h.before_close_cb) {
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
        if runtime::uv_is_closing(handle) == 0 {
            runtime::uv_close(handle, Some(close_native));
        }
    }
}
unsafe fn close_callback(handle: *mut c_void, h: &Host) {
    unsafe {
        let s = read::<*mut c_void>(handle, (*h.runtime).handle_data);
        if !s.is_null() {
            if let Some(callback) = read::<Option<Callback>>(s, stream_host::CLOSE_CB) {
                callback(s, read(s, stream_host::CLOSE_CB_DATA));
            }
            // Re-read after the public callback: it may change the internal callback/data.
            if let Some(callback) = read::<Option<Callback>>(s, h.internal_close_cb) {
                callback(s, read(s, h.internal_data));
            }
        }
    }
}
unsafe extern "C" fn close_native(handle: *mut c_void) {
    unsafe {
        close_callback(handle, native_host());
    }
}
pub(crate) unsafe fn reovim_event_stream_set_blocking(
    fd: i32,
    blocking: bool,
    loop_: *mut c_void,
    pipe: *mut c_void,
    h: *const Host,
) -> i32 {
    unsafe {
        let h = &*h;
        let r = &*h.runtime;
        runtime::uv_loop_init(loop_);
        stream_host::uv_pipe_init(loop_, pipe, 0);
        stream_host::uv_pipe_open(pipe, fd);
        let result = stream_host::uv_stream_set_blocking(pipe, i32::from(blocking));
        runtime::uv_close(pipe, None);
        runtime::uv_run(loop_, r.run_nowait);
        runtime::uv_loop_close(loop_);
        result
    }
}

fn scratch_words(bytes: usize) -> usize {
    bytes.div_ceil(core::mem::size_of::<u128>()).max(1)
}

pub(crate) unsafe fn set_blocking(fd: i32, blocking: bool) -> i32 {
    unsafe {
        let h = native_host();
        let mut loop_buf = vec![0u128; scratch_words(super::stream_host::uv_loop_size())];
        let mut pipe_buf =
            vec![0u128; scratch_words(super::stream_host::uv_handle_size(stream_host::PIPE_TYPE))];
        reovim_event_stream_set_blocking(
            fd,
            blocking,
            loop_buf.as_mut_ptr().cast(),
            pipe_buf.as_mut_ptr().cast(),
            h,
        )
    }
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

#[cfg(test)]
mod tests {
    use super::scratch_words;

    #[test]
    fn scratch_words_rounds_up_to_16_byte_alignment() {
        assert_eq!(scratch_words(0), 1);
        assert_eq!(scratch_words(1), 1);
        assert_eq!(scratch_words(16), 1);
        assert_eq!(scratch_words(17), 2);
        assert_eq!(scratch_words(1024), 64);
    }
}
