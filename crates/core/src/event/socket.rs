//! Socket controller and callbacks own retries, queues and close waiting.
use super::{
    loop_state::{self, read, write},
    multiqueue as q, runtime,
    socket_host::{self, Host, native_host},
    stream, stream_host,
};
use crate::{
    allocation::{reovim_xfree, reovim_xstrdup},
    filesystem::{operations::os_remove, os_path_exists},
    os_time::reovim_os_hrtime,
    paths::path_tail,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
type Connection = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
type Close = unsafe extern "C" fn(*mut c_void, *mut c_void);
unsafe fn length(text: *const u8) -> usize {
    unsafe { CStr::from_ptr(text.cast()).to_bytes().len() }
}
unsafe fn host_end(address: *mut u8, _h: &Host) -> *mut u8 {
    unsafe {
        if address.is_null() {
            return ptr::null_mut();
        }
        let bytes = CStr::from_ptr(address.cast()).to_bytes();
        if bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/')
        {
            return ptr::null_mut();
        }
        match bytes.iter().rposition(|&b| b == b':') {
            Some(i) if i != 0 => address.add(i),
            _ => ptr::null_mut(),
        }
    }
}
unsafe fn until(ms: i64, h: &Host, mut done: impl FnMut() -> bool) {
    unsafe {
        let r = &*(*h.base).runtime;
        let mut remaining = ms;
        let mut before = if ms > 0 { reovim_os_hrtime() } else { 0 };
        while !done() {
            loop_state::reovim_event_loop_loop_poll_events(h.main_loop, remaining, r);
            if remaining == 0 {
                break;
            }
            if remaining > 0 {
                let now = reovim_os_hrtime();
                remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
                before = now;
                if remaining <= 0 {
                    break;
                }
            }
        }
    }
}
unsafe fn init(loop_: *mut c_void, w: *mut c_void, endpoint: *const u8, h: &Host) -> i32 {
    unsafe {
        let sh = &*h.base;
        let r = &*sh.runtime;
        let addr = w.byte_add(h.address).cast::<u8>();
        let n = length(endpoint).min(h.address_size - 1);
        ptr::copy(endpoint, addr, n);
        *addr.add(n) = 0;
        let end = host_end(addr, h);
        let uv = w.byte_add(h.uv);
        if !end.is_null() {
            *end = 0;
            let mut port = end.add(1);
            let mut parsed = 0i64;
            let mut cursor = port;
            if !(h.digits)(&mut cursor, &mut parsed) || !(0..=65535).contains(&parsed) {
                (h.log)(0, port, 0);
                return h.invalid;
            }
            if *port == 0 {
                port = ptr::null_mut();
            }
            let mut ai = ptr::null_mut();
            let status = (h.lookup)(loop_.byte_add(r.loop_uv), addr, port, false, &mut ai);
            if status != 0 {
                (h.log)(1, endpoint, 0);
                return status;
            }
            write(w, h.addrinfo, ai);
            socket_host::uv_tcp_init(loop_.byte_add(r.loop_uv), uv);
            socket_host::uv_tcp_nodelay(uv, 1);
        } else {
            stream_host::uv_pipe_init(loop_.byte_add(r.loop_uv), uv, 0);
        }
        write(w, h.stream, uv);
        write(uv, r.handle_data, w);
        write(w, h.callback, None::<Connection>);
        write(w, h.close_callback, None::<Close>);
        write(w, h.events, ptr::null_mut::<q::Queue>());
        write(w, h.data, ptr::null_mut::<c_void>());
        0
    }
}
unsafe fn append_port(w: *mut c_void, port: u16, h: &Host) {
    unsafe {
        let addr = w.byte_add(h.address).cast::<u8>();
        let len = length(addr);
        let mut digits = [0u8; 5];
        let mut value = port;
        let mut count = 0;
        loop {
            digits[count] = b'0' + (value % 10) as u8;
            count += 1;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        let available = h.address_size - len;
        let mut used = 0;
        if available > 1 {
            *addr.add(len) = b':';
            used = 1;
            for i in (0..count).rev() {
                if used + 1 >= available {
                    break;
                }
                *addr.add(len + used) = digits[i];
                used += 1;
            }
        }
        if available != 0 {
            *addr.add(len + used) = 0;
        }
    }
}
unsafe fn start(w: *mut c_void, backlog: i32, cb: Connection, h: &Host) -> i32 {
    unsafe {
        let sh = &*h.base;
        let r = &*sh.runtime;
        write(w, h.callback, Some(cb));
        let mut result = h.invalid;
        let uv = w.byte_add(h.uv);
        let addr = w.byte_add(h.address).cast::<u8>();
        let handle = read::<*mut c_void>(w, h.stream);
        if read::<i32>(handle, h.handle_type) == h.tcp_type {
            let mut ai = read::<*mut c_void>(w, h.addrinfo);
            while !ai.is_null() {
                result = socket_host::uv_tcp_bind(uv, read(ai, h.ai_address), 0);
                if result == 0 {
                    result = socket_host::uv_listen(handle, backlog, connection_native);
                    if result == 0 {
                        append_port(w, (h.get_port)(uv), h);
                        break;
                    }
                }
                ai = read(ai, h.ai_next);
            }
            socket_host::uv_freeaddrinfo(read(w, h.addrinfo));
        } else {
            result = socket_host::uv_pipe_bind2(uv, addr, length(addr), h.no_truncate as u32);
            if result == h.access || result == h.in_use {
                let loop_ = read::<*mut c_void>(read(handle, r.handle_loop), r.uv_data);
                if !(h.alive_scratch)(loop_, addr) {
                    (h.log)(2, addr, 0);
                    let removed = os_remove(addr);
                    if removed != 0 {
                        (h.log)(3, addr, removed);
                    } else {
                        let uv_loop = read::<*mut c_void>(uv, r.handle_loop);
                        let mut closed = false;
                        let closed_ptr = ptr::addr_of_mut!(closed);
                        write(uv, r.handle_data, closed_ptr);
                        runtime::uv_close(uv, Some(early_native));
                        until(-1, h, || closed_ptr.read());
                        stream_host::uv_pipe_init(uv_loop, uv, 0);
                        write(w, h.stream, uv);
                        write(uv, r.handle_data, w);
                        result = socket_host::uv_pipe_bind2(
                            uv,
                            addr,
                            length(addr),
                            h.no_truncate as u32,
                        );
                    }
                } else {
                    (h.log)(4, addr, 0);
                }
            }
            if result == 0 {
                result = socket_host::uv_listen(read(w, h.stream), backlog, connection_native);
            }
        }
        assert!(result <= 0);
        if result == h.access {
            *path_tail(addr) = 0;
            if !os_path_exists(addr) {
                result = h.no_entry;
            }
        }
        result
    }
}
unsafe fn accept(w: *mut c_void, s: *mut c_void, h: &Host) -> i32 {
    unsafe {
        let sh = &*h.base;
        let r = &*sh.runtime;
        let parent = read::<*mut c_void>(w, h.stream);
        let client = s.byte_add(sh.uv);
        let loop_ = read::<*mut c_void>(w.byte_add(h.uv), r.handle_loop);
        if read::<i32>(parent, h.handle_type) == h.tcp_type {
            socket_host::uv_tcp_init(loop_, client);
            socket_host::uv_tcp_nodelay(client, 1);
        } else {
            stream_host::uv_pipe_init(loop_, client, 0);
        }
        let status = socket_host::uv_accept(parent, client);
        if status != 0 {
            runtime::uv_close(client, None);
            return status;
        }
        stream::init(ptr::null_mut(), s, -1, client, sh);
        0
    }
}
unsafe fn close(w: *mut c_void, cb: Option<Close>, h: &Host) {
    unsafe {
        write(w, h.close_callback, cb);
        runtime::uv_close(read(w, h.stream), Some(close_native));
    }
}
unsafe fn connection_event(argv: *mut *mut c_void, h: &Host) {
    unsafe {
        let w = *argv;
        let cb = read::<Connection>(w, h.callback);
        cb(w, *argv.add(1) as usize as i32, read(w, h.data));
    }
}
unsafe fn connection(handle: *mut c_void, status: i32, h: &Host) {
    unsafe {
        let r = &*(*h.base).runtime;
        let w = read::<*mut c_void>(handle, r.handle_data);
        let queue = read::<*mut q::Queue>(w, h.events);
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = w;
        argv[1] = status as usize as *mut c_void;
        if queue.is_null() {
            connection_event(argv.as_mut_ptr(), h);
        } else {
            q::reovim_multiqueue_put_event(
                queue,
                q::Event {
                    handler: Some(event_native),
                    argv,
                },
                r.allocation,
            );
        }
    }
}
unsafe fn close_callback(handle: *mut c_void, h: &Host) {
    unsafe {
        let w = read::<*mut c_void>(handle, (*(*h.base).runtime).handle_data);
        if let Some(cb) = read::<Option<Close>>(w, h.close_callback) {
            cb(w, read(w, h.data));
        }
    }
}
unsafe fn connect_callback(req: *mut c_void, status: i32, h: &Host) {
    unsafe {
        let ret = read::<*mut i32>(req, h.request_data);
        *ret = status;
        if status != 0 {
            let handle = read::<*mut c_void>(req, h.request_handle);
            stream::may_close(read(handle, (*(*h.base).runtime).handle_data), &*h.base);
        }
    }
}
unsafe fn closed(_s: *mut c_void, data: *mut c_void, _h: &Host) {
    unsafe {
        *data.cast::<bool>() = true;
    }
}
unsafe fn early(handle: *mut c_void, h: &Host) {
    unsafe {
        *read::<*mut bool>(handle, (*(*h.base).runtime).handle_data) = true;
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn connect(
    loop_: *mut c_void,
    s: *mut c_void,
    tcp: bool,
    address: *const u8,
    timeout: i32,
    error: *mut *const u8,
    req: *mut c_void,
    h: &Host,
) -> bool {
    unsafe {
        let sh = &*h.base;
        let r = &*sh.runtime;
        let mut status = 1i32;
        let status_ptr = ptr::addr_of_mut!(status);
        write(req, h.request_data, status_ptr);
        let mut info = ptr::null_mut();
        let mut addr = ptr::null_mut();
        let mut success = false;
        if tcp {
            addr = reovim_xstrdup(address, r.allocation);
            let bytes = CStr::from_ptr(addr.cast()).to_bytes();
            let end = bytes.iter().rposition(|&b| b == b':');
            if let Some(index) = end {
                let end = addr.add(index);
                *end = 0;
                if (h.lookup)(loop_.byte_add(r.loop_uv), addr, end.add(1), true, &mut info) != 0 {
                    *error = (h.translate)(c"failed to lookup host or port".as_ptr().cast());
                }
            } else {
                *error = (h.translate)(c"tcp address must be host:port".as_ptr().cast());
            }
        }
        if !tcp || !info.is_null() {
            let mut ai = info;
            loop {
                let uv = s.byte_add(sh.uv);
                if tcp {
                    socket_host::uv_tcp_init(loop_.byte_add(r.loop_uv), uv);
                    socket_host::uv_tcp_nodelay(uv, 1);
                    socket_host::uv_tcp_connect(req, uv, read(ai, h.ai_address), connect_native);
                } else {
                    stream_host::uv_pipe_init(loop_.byte_add(r.loop_uv), uv, 0);
                    socket_host::uv_pipe_connect(req, uv, address, connect_native);
                }
                stream::init(ptr::null_mut(), s, -1, uv, sh);
                let mut is_closed = false;
                let closed_ptr = ptr::addr_of_mut!(is_closed);
                write(s, sh.internal_close_cb, Some(closed_native as Close));
                write(s, sh.internal_data, closed_ptr);
                *status_ptr = 1;
                until(timeout as i64, h, || status_ptr.read() != 1);
                if status_ptr.read() == 0 {
                    success = true;
                    break;
                }
                stream::may_close(s, sh);
                until(-1, h, || closed_ptr.read());
                if tcp {
                    ai = read(ai, h.ai_next);
                    if !ai.is_null() {
                        continue;
                    }
                }
                *error = (h.translate)(c"connection refused".as_ptr().cast());
                break;
            }
        }
        write(s, sh.internal_close_cb, None::<Close>);
        write(s, sh.internal_data, ptr::null_mut::<c_void>());
        reovim_xfree(addr.cast(), r.allocation);
        socket_host::uv_freeaddrinfo(info);
        success
    }
}
unsafe fn alive(
    loop_: *mut c_void,
    addr: *const u8,
    s: *mut c_void,
    req: *mut c_void,
    h: &Host,
) -> bool {
    unsafe {
        ptr::write_bytes(s.cast::<u8>(), 0, h.read_size);
        let mut error = ptr::null();
        if !connect(loop_, s, false, addr, 500, &mut error, req, h) {
            return false;
        }
        let sh = &*h.base;
        let mut is_closed = false;
        let closed_ptr = ptr::addr_of_mut!(is_closed);
        write(s, sh.internal_close_cb, Some(closed_native as Close));
        write(s, sh.internal_data, closed_ptr);
        stream::may_close(s, sh);
        until(-1, h, || closed_ptr.read());
        true
    }
}
unsafe extern "C" fn connection_native(handle: *mut c_void, status: i32) {
    unsafe {
        connection(handle, status, native_host());
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
    unsafe {
        connection_event(argv, native_host());
    }
}
unsafe extern "C" fn close_native(handle: *mut c_void) {
    unsafe {
        close_callback(handle, native_host());
    }
}
unsafe extern "C" fn connect_native(req: *mut c_void, status: i32) {
    unsafe {
        connect_callback(req, status, native_host());
    }
}
unsafe extern "C" fn closed_native(s: *mut c_void, data: *mut c_void) {
    unsafe {
        closed(s, data, native_host());
    }
}
unsafe extern "C" fn early_native(handle: *mut c_void) {
    unsafe {
        early(handle, native_host());
    }
}
const UV_CONNECT: i32 = 2;

fn scratch_words(bytes: usize) -> usize {
    bytes.div_ceil(core::mem::size_of::<u128>()).max(1)
}

/// # Safety
/// Retains Neovim's C `socket_connect` entry point contract.
#[unsafe(export_name = "socket_connect")]
pub unsafe extern "C" fn entry_socket_connect(
    loop_: *mut c_void,
    s: *mut c_void,
    tcp: bool,
    address: *const u8,
    timeout: i32,
    error: *mut *const u8,
) -> bool {
    unsafe {
        let mut req = vec![0u128; scratch_words(socket_host::uv_req_size(UV_CONNECT))];
        connect(
            loop_,
            s,
            tcp,
            address,
            timeout,
            error,
            req.as_mut_ptr().cast(),
            native_host(),
        )
    }
}

macro_rules! export {
    (shim $name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native layout/scratch and callback payloads remain live until completion and close.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
    };
    (helper $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
        /// # Safety
        /// Retains Neovim's C socket entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
}
export!(entry "socket_address_tcp_host_end", entry_socket_address_tcp_host_end, reovim_event_socket_socket_address_tcp_host_end, host_end, (address: *mut u8) -> *mut u8);
export!(entry "socket_watcher_init", entry_socket_watcher_init, reovim_event_socket_socket_watcher_init, init, (loop_: *mut c_void, w: *mut c_void, endpoint: *const u8) -> i32);
export!(entry "socket_watcher_start", entry_socket_watcher_start, reovim_event_socket_socket_watcher_start, start, (w: *mut c_void, backlog: i32, cb: Connection) -> i32);
export!(entry "socket_watcher_accept", entry_socket_watcher_accept, reovim_event_socket_socket_watcher_accept, accept, (w: *mut c_void, s: *mut c_void) -> i32);
export!(entry "socket_watcher_close", entry_socket_watcher_close, reovim_event_socket_socket_watcher_close, close, (w: *mut c_void, cb: Option<Close>) -> ());
export!(shim reovim_event_socket_alive, alive, (loop_: *mut c_void, addr: *const u8, s: *mut c_void, req: *mut c_void) -> bool);
export!(shim reovim_event_socket_connection_cb, connection, (handle: *mut c_void, status: i32) -> ());
export!(helper reovim_event_socket_connect, connect, (loop_: *mut c_void, s: *mut c_void, tcp: bool, address: *const u8, timeout: i32, error: *mut *const u8, req: *mut c_void) -> bool);

pub(crate) unsafe fn socket_address_tcp_host_end(address: *mut u8) -> *mut u8 {
    unsafe {
        reovim_event_socket_socket_address_tcp_host_end(address, crate::host_tables::socket())
    }
}
