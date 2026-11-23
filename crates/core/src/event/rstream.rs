//! Read buffer production, consumption and close lifetime stay in Rust.
use super::{
    loop_state::{read, write},
    multiqueue as q,
    rstream_host::{self, Host, native_host},
    stream,
};
use crate::allocation::{reovim_alloc_block, reovim_free_block};
use core::{ffi::c_void, ptr};
type ReadCallback = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut c_void, bool) -> usize;
unsafe fn space(s: *mut c_void, h: &Host) -> usize {
    unsafe {
        read::<*mut u8>(s, h.buffer)
            .add(h.block_size)
            .offset_from(read(s, h.write_pos)) as usize
    }
}
unsafe fn available(s: *mut c_void, h: &Host) -> usize {
    unsafe { read::<*mut u8>(s, h.write_pos).offset_from(read(s, h.read_pos)) as usize }
}
unsafe fn init(s: *mut c_void, h: &Host) {
    unsafe {
        let sh = &*h.stream;
        write(s, h.read_cb, None::<ReadCallback>);
        write(s, h.num_bytes, 0usize);
        let p = reovim_alloc_block((*sh.runtime).allocation).cast::<u8>();
        for offset in [h.buffer, h.read_pos, h.write_pos] {
            write(s, offset, p);
        }
        write(
            s,
            sh.close_cb,
            Some(close_native as unsafe extern "C" fn(*mut c_void, *mut c_void)),
        );
        write(s, sh.close_cb_data, s);
    }
}
unsafe fn init_fd(loop_: *mut c_void, s: *mut c_void, fd: i32, h: &Host) {
    unsafe {
        stream::init(loop_, s, fd, ptr::null_mut(), &*h.stream);
        init(s, h);
    }
}
unsafe fn init_stream(s: *mut c_void, uv: *mut c_void, h: &Host) {
    unsafe {
        stream::init(ptr::null_mut(), s, -1, uv, &*h.stream);
        init(s, h);
    }
}
unsafe fn start_inner(s: *mut c_void, h: &Host) {
    unsafe {
        let sh = &*h.stream;
        let uv = read::<*mut c_void>(s, sh.uvstream);
        if uv.is_null() {
            rstream_host::uv_idle_start(s.byte_add(sh.uv), idle_native);
        } else {
            rstream_host::uv_read_start(uv, alloc_native, read_native);
        }
    }
}
unsafe fn stop_inner(s: *mut c_void, h: &Host) {
    unsafe {
        let sh = &*h.stream;
        let uv = read::<*mut c_void>(s, sh.uvstream);
        if uv.is_null() {
            rstream_host::uv_idle_stop(s.byte_add(sh.uv));
        } else {
            rstream_host::uv_read_stop(uv);
        }
    }
}
unsafe fn start(s: *mut c_void, cb: Option<ReadCallback>, data: *mut c_void, h: &Host) {
    unsafe {
        write(s, h.read_cb, cb);
        write(s, (*h.stream).cb_data, data);
        write(s, h.want_read, true);
        if !read::<bool>(s, h.paused_full) {
            start_inner(s, h);
        }
    }
}
unsafe fn stop(s: *mut c_void, h: &Host) {
    unsafe {
        stop_inner(s, h);
        write(s, h.want_read, false);
    }
}
unsafe fn alloc(handle: *mut c_void, _suggested: usize, buf: *mut c_void, h: &Host) {
    unsafe {
        let s = read::<*mut c_void>(handle, (*(*h.stream).runtime).handle_data);
        (h.fill_buf)(buf, read(s, h.write_pos), space(s, h));
    }
}
unsafe fn invoke(s: *mut c_void, eof: bool, h: &Host) {
    unsafe {
        let sh = &*h.stream;
        write(s, h.did_eof, read::<bool>(s, h.did_eof) | eof);
        if space(s, h) == 0 {
            stop_inner(s, h);
            write(s, h.paused_full, true);
        }
        if read::<bool>(s, h.pending_read) {
            return;
        }
        write(
            s,
            sh.pending_reqs,
            read::<usize>(s, sh.pending_reqs).wrapping_add(1),
        );
        write(s, h.pending_read, true);
        let queue = read::<*mut q::Queue>(s, sh.events);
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
                (*sh.runtime).allocation,
            );
        }
    }
}
unsafe fn read_callback(uv: *mut c_void, count: isize, _buf: *const c_void, h: &Host) {
    unsafe {
        let sh = &*h.stream;
        let s = read::<*mut c_void>(uv, (*sh.runtime).handle_data);
        if count <= 0 {
            if count == h.no_buffers as isize || count == 0 {
                return;
            }
            if count == h.eof as isize && read::<i32>(uv, h.handle_type) == sh.tty_type {
                invoke(s, true, h);
            } else {
                (h.log_error)(s, count as i32);
                rstream_host::uv_read_stop(uv);
                invoke(s, true, h);
            }
            return;
        }
        write(
            s,
            h.num_bytes,
            read::<usize>(s, h.num_bytes).wrapping_add(count as usize),
        );
        write(
            s,
            h.write_pos,
            read::<*mut u8>(s, h.write_pos).add(count as usize),
        );
        invoke(s, false, h);
    }
}
unsafe fn idle(handle: *mut c_void, h: &Host) {
    unsafe {
        let sh = &*h.stream;
        let r = &*sh.runtime;
        let s = read::<*mut c_void>(handle, r.handle_data);
        let buf = s.byte_add(h.uvbuf);
        (h.fill_buf)(buf, read(s, h.write_pos), space(s, h));
        let result = (h.file_read)(
            read(handle, r.handle_loop),
            read(s, sh.fd),
            buf,
            read(s, sh.fpos),
        );
        if result <= 0 {
            rstream_host::uv_idle_stop(s.byte_add(sh.uv));
            invoke(s, true, h);
            return;
        }
        write(
            s,
            h.write_pos,
            read::<*mut u8>(s, h.write_pos).add(result as usize),
        );
        write(
            s,
            sh.fpos,
            read::<i64>(s, sh.fpos).wrapping_add(result as i64),
        );
        invoke(s, false, h);
    }
}
unsafe fn consume(s: *mut c_void, consumed: usize, h: &Host) {
    unsafe {
        let mut p = read::<*mut u8>(s, h.read_pos).add(consumed);
        write(s, h.read_pos, p);
        let end = read::<*mut u8>(s, h.write_pos);
        let remaining = end.offset_from(p) as usize;
        let buffer = read::<*mut u8>(s, h.buffer);
        if remaining > 0 && p > buffer {
            ptr::copy(p, buffer, remaining);
            p = buffer;
            write(s, h.read_pos, p);
            write(s, h.write_pos, p.add(remaining));
        } else if remaining == 0 {
            write(s, h.read_pos, buffer);
            write(s, h.write_pos, buffer);
        }
        if read::<bool>(s, h.want_read) && read::<bool>(s, h.paused_full) && space(s, h) > 0 {
            assert!(read::<Option<ReadCallback>>(s, h.read_cb).is_some());
            write(s, h.paused_full, false);
            start_inner(s, h);
        }
    }
}
unsafe fn event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let s = *argv;
        let sh = &*h.stream;
        write(s, h.pending_read, false);
        if let Some(cb) = read::<Option<ReadCallback>>(s, h.read_cb) {
            let n = available(s, h);
            let consumed = cb(
                s,
                read(s, h.read_pos),
                n,
                read(s, sh.cb_data),
                read(s, h.did_eof),
            );
            assert!(consumed <= n);
            consume(s, consumed, h);
        }
        write(
            s,
            sh.pending_reqs,
            read::<usize>(s, sh.pending_reqs).wrapping_sub(1),
        );
        if read::<bool>(s, sh.closed) && read::<usize>(s, sh.pending_reqs) == 0 {
            stream::close_handle(s, sh);
        }
    }
}
unsafe fn close(s: *mut c_void, data: *mut c_void, h: &Host) {
    unsafe {
        assert!(!data.is_null() && s == data);
        let buffer = read::<*mut c_void>(data, h.buffer);
        if !buffer.is_null() {
            reovim_free_block(buffer, (*(*h.stream).runtime).allocation);
        }
    }
}
unsafe fn may_close(s: *mut c_void, h: &Host) {
    unsafe {
        stream::may_close(s, &*h.stream);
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
