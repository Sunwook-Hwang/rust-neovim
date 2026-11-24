//! Read buffer production, consumption and close lifetime stay in Rust.
use super::{
    loop_state::{read, write},
    multiqueue as q,
    rstream_host::{self, Host, native_host, rstream_hf},
    runtime::{self, runtime_hf},
    stream, stream_host,
};
use crate::allocation::{reovim_alloc_block, reovim_free_block};
use core::{ffi::c_void, ptr};
type ReadCallback = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;
unsafe fn space(s: *mut c_void, _h: &Host) -> usize {
    unsafe {
        read::<*mut u8>(s, rstream_host::BUFFER)
            .add(rstream_host::BLOCK_SIZE)
            .offset_from(read(s, rstream_host::WRITE_POS)) as usize
    }
}
unsafe fn available(s: *mut c_void, _h: &Host) -> usize {
    unsafe {
        read::<*mut u8>(s, rstream_host::WRITE_POS).offset_from(read(s, rstream_host::READ_POS))
            as usize
    }
}
unsafe fn init(s: *mut c_void, _h: &Host) {
    unsafe {
        write(s, rstream_host::READ_CB, None::<ReadCallback>);
        write(s, rstream_host::NUM_BYTES, 0usize);
        let p = reovim_alloc_block(runtime_hf::allocation()).cast::<u8>();
        for offset in [
            rstream_host::BUFFER,
            rstream_host::READ_POS,
            rstream_host::WRITE_POS,
        ] {
            write(s, offset, p);
        }
        write(
            s,
            stream_host::CLOSE_CB,
            Some(close_native as unsafe extern "C" fn(*mut c_void, *mut c_void)),
        );
        write(s, stream_host::CLOSE_CB_DATA, s);
    }
}
unsafe fn init_fd(loop_: *mut c_void, s: *mut c_void, fd: i32, h: &Host) {
    unsafe {
        stream::init(loop_, s, fd, ptr::null_mut(), &*rstream_hf::stream());
        init(s, h);
    }
}
unsafe fn init_stream(s: *mut c_void, uv: *mut c_void, h: &Host) {
    unsafe {
        stream::init(ptr::null_mut(), s, -1, uv, &*rstream_hf::stream());
        init(s, h);
    }
}
unsafe fn start_inner(s: *mut c_void, _h: &Host) {
    unsafe {
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if uv.is_null() {
            rstream_host::uv_idle_start(s.byte_add(stream_host::UV), idle_native);
        } else {
            rstream_host::uv_read_start(uv, alloc_native, read_native);
        }
    }
}
unsafe fn stop_inner(s: *mut c_void, _h: &Host) {
    unsafe {
        let uv = read::<*mut c_void>(s, stream_host::UVSTREAM);
        if uv.is_null() {
            rstream_host::uv_idle_stop(s.byte_add(stream_host::UV));
        } else {
            rstream_host::uv_read_stop(uv);
        }
    }
}
unsafe fn start(s: *mut c_void, cb: Option<ReadCallback>, data: *mut c_void, h: &Host) {
    unsafe {
        write(s, rstream_host::READ_CB, cb);
        write(s, stream_host::CB_DATA, data);
        write(s, rstream_host::WANT_READ, true);
        if !read::<bool>(s, rstream_host::PAUSED_FULL) {
            start_inner(s, h);
        }
    }
}
unsafe fn stop(s: *mut c_void, h: &Host) {
    unsafe {
        stop_inner(s, h);
        write(s, rstream_host::WANT_READ, false);
    }
}
unsafe fn alloc(handle: *mut c_void, _suggested: usize, buf: *mut c_void, h: &Host) {
    unsafe {
        let s = read::<*mut c_void>(handle, runtime::HANDLE_DATA);
        super::libuv_proc::retired::reovim_rstream_fill_buf(
            buf,
            read(s, rstream_host::WRITE_POS),
            space(s, h),
        );
    }
}
unsafe fn invoke(s: *mut c_void, eof: bool, h: &Host) {
    unsafe {
        write(
            s,
            rstream_host::DID_EOF,
            read::<bool>(s, rstream_host::DID_EOF) | eof,
        );
        if space(s, h) == 0 {
            stop_inner(s, h);
            write(s, rstream_host::PAUSED_FULL, true);
        }
        if read::<bool>(s, rstream_host::PENDING_READ) {
            return;
        }
        write(
            s,
            stream_host::PENDING_REQS,
            read::<usize>(s, stream_host::PENDING_REQS).wrapping_add(1),
        );
        write(s, rstream_host::PENDING_READ, true);
        let queue = read::<*mut q::Queue>(s, stream_host::EVENTS);
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = s;
        if queue.is_null() {
            event(argv.as_mut_ptr(), h);
        } else {
            q::reovim_multiqueue_put_event(
                queue,
                q::Event {
                    handler: Some(event_native),
                    argv,
                },
                runtime_hf::allocation(),
            );
        }
    }
}
unsafe fn read_callback(uv: *mut c_void, count: isize, _buf: *const c_void, h: &Host) {
    unsafe {
        let s = read::<*mut c_void>(uv, runtime::HANDLE_DATA);
        if count <= 0 {
            if count == rstream_host::NO_BUFFERS as isize || count == 0 {
                return;
            }
            if count == rstream_host::EOF as isize
                && read::<i32>(uv, rstream_host::HANDLE_TYPE) == stream_host::TTY_TYPE
            {
                invoke(s, true, h);
            } else {
                rstream_host::uv_read_stop(uv);
                invoke(s, true, h);
            }
            return;
        }
        write(
            s,
            rstream_host::NUM_BYTES,
            read::<usize>(s, rstream_host::NUM_BYTES).wrapping_add(count as usize),
        );
        write(
            s,
            rstream_host::WRITE_POS,
            read::<*mut u8>(s, rstream_host::WRITE_POS).add(count as usize),
        );
        invoke(s, false, h);
    }
}
unsafe fn idle(handle: *mut c_void, h: &Host) {
    unsafe {
        let s = read::<*mut c_void>(handle, runtime::HANDLE_DATA);
        let buf = s.byte_add(rstream_host::UVBUF);
        super::libuv_proc::retired::reovim_rstream_fill_buf(
            buf,
            read(s, rstream_host::WRITE_POS),
            space(s, h),
        );
        let result = super::libuv_proc::retired::reovim_rstream_file_read(
            read(handle, runtime::HANDLE_LOOP),
            read(s, stream_host::FD),
            buf,
            read(s, stream_host::FPOS),
        );
        if result <= 0 {
            rstream_host::uv_idle_stop(s.byte_add(stream_host::UV));
            invoke(s, true, h);
            return;
        }
        write(
            s,
            rstream_host::WRITE_POS,
            read::<*mut u8>(s, rstream_host::WRITE_POS).add(result as usize),
        );
        write(
            s,
            stream_host::FPOS,
            read::<i64>(s, stream_host::FPOS).wrapping_add(result as i64),
        );
        invoke(s, false, h);
    }
}
unsafe fn consume(s: *mut c_void, consumed: usize, h: &Host) {
    unsafe {
        let mut p = read::<*mut u8>(s, rstream_host::READ_POS).add(consumed);
        write(s, rstream_host::READ_POS, p);
        let end = read::<*mut u8>(s, rstream_host::WRITE_POS);
        let remaining = end.offset_from(p) as usize;
        let buffer = read::<*mut u8>(s, rstream_host::BUFFER);
        if remaining > 0 && p > buffer {
            ptr::copy(p, buffer, remaining);
            p = buffer;
            write(s, rstream_host::READ_POS, p);
            write(s, rstream_host::WRITE_POS, p.add(remaining));
        } else if remaining == 0 {
            write(s, rstream_host::READ_POS, buffer);
            write(s, rstream_host::WRITE_POS, buffer);
        }
        if read::<bool>(s, rstream_host::WANT_READ)
            && read::<bool>(s, rstream_host::PAUSED_FULL)
            && space(s, h) > 0
        {
            assert!(read::<Option<ReadCallback>>(s, rstream_host::READ_CB).is_some());
            write(s, rstream_host::PAUSED_FULL, false);
            start_inner(s, h);
        }
    }
}
unsafe fn event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let s = *argv;
        let sh = &*rstream_hf::stream();
        write(s, rstream_host::PENDING_READ, false);
        if let Some(cb) = read::<Option<ReadCallback>>(s, rstream_host::READ_CB) {
            let n = available(s, h);
            let consumed = cb(
                s,
                read(s, rstream_host::READ_POS),
                n,
                read(s, stream_host::CB_DATA),
                read(s, rstream_host::DID_EOF),
            );
            assert!(consumed <= n);
            consume(s, consumed, h);
        }
        write(
            s,
            stream_host::PENDING_REQS,
            read::<usize>(s, stream_host::PENDING_REQS).wrapping_sub(1),
        );
        if read::<bool>(s, stream_host::CLOSED) && read::<usize>(s, stream_host::PENDING_REQS) == 0
        {
            stream::close_handle(s, sh);
        }
    }
}
unsafe fn close(s: *mut c_void, data: *mut c_void, _h: &Host) {
    unsafe {
        assert!(!data.is_null() && s == data);
        let buffer = read::<*mut c_void>(data, rstream_host::BUFFER);
        if !buffer.is_null() {
            reovim_free_block(buffer, runtime_hf::allocation());
        }
    }
}
unsafe fn may_close(s: *mut c_void, _h: &Host) {
    unsafe {
        stream::may_close(s, &*rstream_hf::stream());
    }
}
unsafe extern "C" fn alloc_native(handle: *mut c_void, suggested: usize, buf: *mut c_void) {
    unsafe {
        alloc(handle, suggested, buf, native_host());
    }
}
unsafe extern "C" fn read_native(handle: *mut c_void, count: isize, buf: *const c_void) {
    unsafe {
        read_callback(handle, count, buf, native_host());
    }
}
unsafe extern "C" fn idle_native(handle: *mut c_void) {
    unsafe {
        idle(handle, native_host());
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
    unsafe {
        event(argv, native_host());
    }
}
unsafe extern "C" fn close_native(s: *mut c_void, data: *mut c_void) {
    unsafe {
        close(s, data, native_host());
    }
}
macro_rules! export {
    (shim $name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native read stream/handle/buffer layout and pending callback lifetime match the static host.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
        /// # Safety
        /// Retains Neovim's C read stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C read stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
}
export!(entry "rstream_init_fd", entry_rstream_init_fd, reovim_event_rstream_rstream_init_fd, init_fd, (loop_: *mut c_void, s: *mut c_void, fd: i32) -> ());
export!(entry "rstream_init_stream", entry_rstream_init_stream, init_stream, (s: *mut c_void, uv: *mut c_void) -> ());
export!(entry "rstream_init", entry_rstream_init, reovim_event_rstream_rstream_init, init, (s: *mut c_void) -> ());
export!(entry "rstream_start_inner", entry_rstream_start_inner, reovim_event_rstream_rstream_start_inner, start_inner, (s: *mut c_void) -> ());
export!(entry "rstream_stop_inner", entry_rstream_stop_inner, reovim_event_rstream_rstream_stop_inner, stop_inner, (s: *mut c_void) -> ());
export!(entry "rstream_start", entry_rstream_start, reovim_event_rstream_rstream_start, start, (s: *mut c_void, cb: Option<ReadCallback>, data: *mut c_void) -> ());
export!(entry "rstream_stop", entry_rstream_stop, reovim_event_rstream_rstream_stop, stop, (s: *mut c_void) -> ());
export!(entry "rstream_available", entry_rstream_available, reovim_event_rstream_rstream_available, available, (s: *mut c_void) -> usize);
export!(entry "rstream_consume", entry_rstream_consume, reovim_event_rstream_rstream_consume, consume, (s: *mut c_void, consumed: usize) -> ());
export!(entry "rstream_may_close", entry_rstream_may_close, reovim_event_rstream_rstream_may_close, may_close, (s: *mut c_void) -> ());
export!(shim reovim_event_rstream_alloc_cb, alloc, (handle: *mut c_void, suggested: usize, buf: *mut c_void) -> ());
export!(shim reovim_event_rstream_read_cb, read_callback, (uv: *mut c_void, count: isize, buf: *const c_void) -> ());
export!(shim reovim_event_rstream_fread_idle_cb, idle, (handle: *mut c_void) -> ());
