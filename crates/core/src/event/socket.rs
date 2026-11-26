//! Socket controller and callbacks own retries, queues and close waiting.
use super::{
    loop_state::{self, read, write},
    multiqueue as q, runtime,
    socket_host::{self, Host, native_host},
    stream, stream_host,
};
use crate::runtime_rs::uv::legacy;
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
unsafe fn until(ms: i64, _h: &Host, mut done: impl FnMut() -> bool) {
    unsafe {
        let r = stream_host::stream_hf::runtime();
        let mut remaining = ms;
        let mut before = if ms > 0 { reovim_os_hrtime() } else { 0 };
        while !done() {
            loop_state::reovim_event_loop_loop_poll_events(
                socket_host::socket_hf::main_loop(),
                remaining,
                r,
            );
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
        let addr = w.byte_add(socket_host::ADDRESS).cast::<u8>();
        let n = length(endpoint).min(socket_host::ADDRESS_SIZE - 1);
        ptr::copy(endpoint, addr, n);
        *addr.add(n) = 0;
        let end = host_end(addr, h);
        let uv = w.byte_add(socket_host::UV);
        if !end.is_null() {
            *end = 0;
            let mut port = end.add(1);
            let mut parsed = 0i64;
            let mut cursor = port;
            if !crate::value::expression::text::retired::entry_try_getdigits(
                &mut cursor,
                &mut parsed,
            ) || !(0..=65535).contains(&parsed)
            {
                super::libuv_proc::retired::reovim_socket_log(0, port, 0);
                return socket_host::INVALID;
            }
            if *port == 0 {
                port = ptr::null_mut();
            }
            let mut ai = ptr::null_mut();
            let status =
                legacy::resolve_socket(legacy::raw_loop(loop_), addr, port, false, &mut ai);
            if status != 0 {
                super::libuv_proc::retired::reovim_socket_log(1, endpoint, 0);
                return status;
            }
            write(w, socket_host::ADDRINFO, ai);
            legacy::init_tcp(legacy::raw_loop(loop_), uv);
            legacy::set_tcp_nodelay(uv, 1);
        } else {
            legacy::init_pipe(legacy::raw_loop(loop_), uv, 0);
        }
        write(w, socket_host::STREAM, uv);
        legacy::set_handle_data(uv, w);
        write(w, socket_host::CALLBACK, None::<Connection>);
        write(w, socket_host::CLOSE_CALLBACK, None::<Close>);
        write(w, socket_host::EVENTS, ptr::null_mut::<q::Queue>());
        write(w, socket_host::DATA, ptr::null_mut::<c_void>());
        0
    }
}
unsafe fn append_port(w: *mut c_void, port: u16, _h: &Host) {
    unsafe {
        let addr = w.byte_add(socket_host::ADDRESS).cast::<u8>();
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
        let available = socket_host::ADDRESS_SIZE - len;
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
        write(w, socket_host::CALLBACK, Some(cb));
        let mut result = socket_host::INVALID;
        let uv = w.byte_add(socket_host::UV);
        let addr = w.byte_add(socket_host::ADDRESS).cast::<u8>();
        let handle = read::<*mut c_void>(w, socket_host::STREAM);
        if legacy::handle_kind(handle) == socket_host::TCP_TYPE {
            let mut ai = read::<*mut c_void>(w, socket_host::ADDRINFO);
            while !ai.is_null() {
                result = legacy::bind_tcp(uv, legacy::socket_address(ai), 0);
                if result == 0 {
                    result = legacy::listen_stream(handle, backlog, legacy::socket_connection);
                    if result == 0 {
                        append_port(w, legacy::socket_port(uv), h);
                        break;
                    }
                }
                ai = legacy::next_socket_address(ai);
            }
            legacy::free_addresses(read(w, socket_host::ADDRINFO));
        } else {
            result = legacy::bind_pipe(uv, addr, length(addr), socket_host::NO_TRUNCATE as u32);
            if result == socket_host::ACCESS || result == socket_host::IN_USE {
                let loop_ = legacy::handle_loop_owner(handle);
                if !super::libuv_proc::retired::reovim_socket_alive_scratch(loop_, addr) {
                    super::libuv_proc::retired::reovim_socket_log(2, addr, 0);
                    let removed = os_remove(addr);
                    if removed != 0 {
                        super::libuv_proc::retired::reovim_socket_log(3, addr, removed);
                    } else {
                        let uv_loop = legacy::handle_loop(uv);
                        let mut closed = false;
                        let closed_ptr = ptr::addr_of_mut!(closed);
                        legacy::set_handle_data(uv, closed_ptr.cast());
                        legacy::close_handle(uv, Some(legacy::socket_retry_closed));
                        until(-1, h, || closed_ptr.read());
                        legacy::init_pipe(uv_loop, uv, 0);
                        write(w, socket_host::STREAM, uv);
                        legacy::set_handle_data(uv, w);
                        result = legacy::bind_pipe(
                            uv,
                            addr,
                            length(addr),
                            socket_host::NO_TRUNCATE as u32,
                        );
                    }
                } else {
                    super::libuv_proc::retired::reovim_socket_log(4, addr, 0);
                }
            }
            if result == 0 {
                result = legacy::listen_stream(
                    read(w, socket_host::STREAM),
                    backlog,
                    legacy::socket_connection,
                );
            }
        }
        assert!(result <= 0);
        if result == socket_host::ACCESS {
            *path_tail(addr) = 0;
            if !os_path_exists(addr) {
                result = socket_host::NO_ENTRY;
            }
        }
        result
    }
}
unsafe fn accept(w: *mut c_void, s: *mut c_void, _h: &Host) -> i32 {
    unsafe {
        let sh = &*socket_host::socket_hf::base();
        let parent = read::<*mut c_void>(w, socket_host::STREAM);
        let client = s.byte_add(stream_host::UV);
        let loop_ = legacy::handle_loop(w.byte_add(socket_host::UV));
        if legacy::handle_kind(parent) == socket_host::TCP_TYPE {
            legacy::init_tcp(loop_, client);
            legacy::set_tcp_nodelay(client, 1);
        } else {
            legacy::init_pipe(loop_, client, 0);
        }
        let status = legacy::accept_stream(parent, client);
        if status != 0 {
            legacy::close_handle(client, None);
            return status;
        }
        stream::init(ptr::null_mut(), s, -1, client, sh);
        0
    }
}
unsafe fn close(w: *mut c_void, cb: Option<Close>, _h: &Host) {
    unsafe {
        write(w, socket_host::CLOSE_CALLBACK, cb);
        legacy::close_handle(read(w, socket_host::STREAM), Some(legacy::socket_closed));
    }
}
unsafe fn connection_event(argv: *mut *mut c_void, _h: &Host) {
    unsafe {
        let w = *argv;
        let cb = read::<Connection>(w, socket_host::CALLBACK);
        cb(w, *argv.add(1) as usize as i32, read(w, socket_host::DATA));
    }
}
unsafe fn connection(handle: *mut c_void, status: i32, h: &Host) {
    unsafe {
        let w = legacy::handle_data(handle);
        let queue = read::<*mut q::Queue>(w, socket_host::EVENTS);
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
                runtime::runtime_hf::allocation(),
            );
        }
    }
}
unsafe fn close_callback(handle: *mut c_void, _h: &Host) {
    unsafe {
        let w = legacy::handle_data(handle);
        if let Some(cb) = read::<Option<Close>>(w, socket_host::CLOSE_CALLBACK) {
            cb(w, read(w, socket_host::DATA));
        }
    }
}
unsafe fn connect_callback(req: *mut c_void, status: i32, _h: &Host) {
    unsafe {
        let ret = legacy::request_data(req).cast::<i32>();
        *ret = status;
        if status != 0 {
            let handle = legacy::connect_stream(req);
            stream::may_close(
                legacy::handle_data(handle),
                &*socket_host::socket_hf::base(),
            );
        }
    }
}
unsafe fn closed(_s: *mut c_void, data: *mut c_void, _h: &Host) {
    unsafe {
        *data.cast::<bool>() = true;
    }
}
unsafe fn early(handle: *mut c_void, _h: &Host) {
    unsafe {
        *legacy::handle_data(handle).cast::<bool>() = true;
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
        let sh = &*socket_host::socket_hf::base();
        let mut status = 1i32;
        let status_ptr = ptr::addr_of_mut!(status);
        legacy::set_request_data(req, status_ptr.cast());
        let mut info = ptr::null_mut();
        let mut addr = ptr::null_mut();
        let mut success = false;
        if tcp {
            addr = reovim_xstrdup(address, runtime::runtime_hf::allocation());
            let bytes = CStr::from_ptr(addr.cast()).to_bytes();
            let end = bytes.iter().rposition(|&b| b == b':');
            if let Some(index) = end {
                let end = addr.add(index);
                *end = 0;
                if legacy::resolve_socket(
                    legacy::raw_loop(loop_),
                    addr,
                    end.add(1),
                    true,
                    &mut info,
                ) != 0
                {
                    *error = c"failed to lookup host or port".as_ptr().cast();
                }
            } else {
                *error = c"tcp address must be host:port".as_ptr().cast();
            }
        }
        if !tcp || !info.is_null() {
            let mut ai = info;
            loop {
                let uv = s.byte_add(stream_host::UV);
                if tcp {
                    legacy::init_tcp(legacy::raw_loop(loop_), uv);
                    legacy::set_tcp_nodelay(uv, 1);
                    legacy::connect_tcp(
                        req,
                        uv,
                        legacy::socket_address(ai),
                        legacy::socket_connect_complete,
                    );
                } else {
                    legacy::init_pipe(legacy::raw_loop(loop_), uv, 0);
                    legacy::connect_pipe(req, uv, address, legacy::socket_connect_complete);
                }
                stream::init(ptr::null_mut(), s, -1, uv, sh);
                let mut is_closed = false;
                let closed_ptr = ptr::addr_of_mut!(is_closed);
                write(
                    s,
                    stream_host::INTERNAL_CLOSE_CB,
                    Some(closed_native as Close),
                );
                write(s, stream_host::INTERNAL_DATA, closed_ptr);
                *status_ptr = 1;
                until(timeout as i64, h, || status_ptr.read() != 1);
                if status_ptr.read() == 0 {
                    success = true;
                    break;
                }
                stream::may_close(s, sh);
                until(-1, h, || closed_ptr.read());
                if tcp {
                    ai = legacy::next_socket_address(ai);
                    if !ai.is_null() {
                        continue;
                    }
                }
                *error = c"connection refused".as_ptr().cast();
                break;
            }
        }
        write(s, stream_host::INTERNAL_CLOSE_CB, None::<Close>);
        write(s, stream_host::INTERNAL_DATA, ptr::null_mut::<c_void>());
        reovim_xfree(addr.cast(), runtime::runtime_hf::allocation());
        legacy::free_addresses(info);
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
        ptr::write_bytes(s.cast::<u8>(), 0, socket_host::READ_SIZE);
        let mut error = ptr::null();
        if !connect(loop_, s, false, addr, 500, &mut error, req, h) {
            return false;
        }
        let sh = &*socket_host::socket_hf::base();
        let mut is_closed = false;
        let closed_ptr = ptr::addr_of_mut!(is_closed);
        write(
            s,
            stream_host::INTERNAL_CLOSE_CB,
            Some(closed_native as Close),
        );
        write(s, stream_host::INTERNAL_DATA, closed_ptr);
        stream::may_close(s, sh);
        until(-1, h, || closed_ptr.read());
        true
    }
}
pub(crate) unsafe fn handle_socket_connection(handle: *mut c_void, status: i32) {
    unsafe {
        connection(handle, status, native_host());
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
    unsafe {
        connection_event(argv, native_host());
    }
}
pub(crate) unsafe fn handle_socket_closed(handle: *mut c_void) {
    unsafe {
        close_callback(handle, native_host());
    }
}
pub(crate) unsafe fn handle_socket_connect_complete(req: *mut c_void, status: i32) {
    unsafe {
        connect_callback(req, status, native_host());
    }
}
unsafe extern "C" fn closed_native(s: *mut c_void, data: *mut c_void) {
    unsafe {
        closed(s, data, native_host());
    }
}
pub(crate) unsafe fn handle_socket_retry_closed(handle: *mut c_void) {
    unsafe {
        early(handle, native_host());
    }
}
/// # Safety
/// Retains Neovim's C `socket_connect` entry point contract.
pub unsafe extern "C" fn entry_socket_connect(
    loop_: *mut c_void,
    s: *mut c_void,
    tcp: bool,
    address: *const u8,
    timeout: i32,
    error: *mut *const u8,
) -> bool {
    legacy::with_connect_request(|request| {
        // SAFETY: the caller provides the editor loop and stream. The request is valid for
        // the callback drain inside connect.
        unsafe {
            connect(
                loop_,
                s,
                tcp,
                address,
                timeout,
                error,
                request,
                native_host(),
            )
        }
    })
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
