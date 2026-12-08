//! Socket controller and callbacks own retries, queues and close waiting.
use super::{
    loop_state::{self, read, write},
    multiqueue as q, socket_host, stream, stream_host,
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
    marker::PhantomData,
    ptr::{self, NonNull},
};
type Connection = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
type Close = unsafe extern "C" fn(*mut c_void, *mut c_void);

/// Borrowed typed handle over a live native `SocketWatcher`.
#[derive(Clone, Copy)]
pub(crate) struct LiveSocketWatcher<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveSocketWatcher<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live `SocketWatcher` for `'a`.
    #[inline(always)]
    pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(socket_host::UV)
            .cast()
    }

    #[inline(always)]
    fn addr_ptr(self) -> *mut u8 {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(socket_host::ADDRESS)
    }

    #[inline(always)]
    pub(crate) fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveSocketWatcher<'a>` guarantees `self.ptr` is a live `SocketWatcher`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveSocketWatcher<'a>` guarantees `self.ptr` is a live writable `SocketWatcher`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }
}
pub(crate) fn is_tcp_address(bytes: &[u8]) -> bool {
    find_host_port_colon(bytes).is_some()
}

fn find_host_port_colon(bytes: &[u8]) -> Option<usize> {
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
        return None;
    }
    bytes.iter().rposition(|&b| b == b':').filter(|&i| i != 0)
}

fn append_port_into(buf: &mut [u8], len: usize, port: u16) -> usize {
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
    let available = buf.len().saturating_sub(len);
    let mut used = 0;
    if available > 1 {
        buf[len] = b':';
        used = 1;
        for i in (0..count).rev() {
            if used + 1 >= available {
                break;
            }
            buf[len + used] = digits[i];
            used += 1;
        }
    }
    if available != 0 {
        buf[len + used] = 0;
    }
    len + used
}

unsafe fn length(text: *const u8) -> usize {
    // SAFETY: Caller passes a valid NUL-terminated string pointer.
    unsafe { CStr::from_ptr(text.cast()).to_bytes().len() }
}
unsafe fn host_end(address: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes null or a valid NUL-terminated address buffer.
    unsafe {
        if address.is_null() {
            return ptr::null_mut();
        }
        let bytes = CStr::from_ptr(address.cast()).to_bytes();
        match find_host_port_colon(bytes) {
            Some(i) => address.add(i),
            None => ptr::null_mut(),
        }
    }
}
fn until(ms: i64, mut done: impl FnMut() -> bool) {
    let mut remaining = ms;
    let mut before = if ms > 0 {
        // SAFETY: Monotonic clock read has no preconditions.
        unsafe { reovim_os_hrtime() }
    } else {
        0
    };
    while !done() {
        // SAFETY: Runs on the main event loop thread while `done` polls stack-local state.
        unsafe {
            loop_state::reovim_event_loop_loop_poll_events(
                socket_host::socket_hf::main_loop(),
                remaining,
            );
        }
        if remaining == 0 {
            break;
        }
        if remaining > 0 {
            // SAFETY: Monotonic clock read has no preconditions.
            let now = unsafe { reovim_os_hrtime() };
            remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
            before = now;
            if remaining <= 0 {
                break;
            }
        }
    }
}
fn init_live(loop_: *mut c_void, sw: LiveSocketWatcher<'_>, endpoint: *const u8) -> i32 {
    // SAFETY: Caller passes valid `Loop`, live `SocketWatcher`, and NUL-terminated `endpoint`.
    unsafe {
        let addr = sw.addr_ptr();
        let n = length(endpoint).min(socket_host::ADDRESS_SIZE - 1);
        ptr::copy(endpoint, addr, n);
        *addr.add(n) = 0;
        let end = host_end(addr);
        let uv = sw.uv_ptr();
        if !end.is_null() {
            *end = 0;
            let mut port = end.add(1);
            let port_bytes = core::ffi::CStr::from_ptr(port.cast()).to_bytes();
            let (parsed, _consumed, ok) = reovim_base::text::try_getdigits_bytes(port_bytes);
            if !ok || !(0..=65535).contains(&parsed) {
                super::libuv_proc::retired::log_socket_event(
                    super::libuv_proc::retired::SocketLogEvent::InvalidPort(port_bytes),
                );
                return socket_host::INVALID;
            }
            if *port == 0 {
                port = ptr::null_mut();
            }
            let mut ai = ptr::null_mut();
            let status =
                legacy::resolve_socket(legacy::raw_loop(loop_), addr, port, false, &mut ai);
            if status != 0 {
                let endpoint_bytes = core::ffi::CStr::from_ptr(endpoint.cast()).to_bytes();
                super::libuv_proc::retired::log_socket_event(
                    super::libuv_proc::retired::SocketLogEvent::HostLookupFailed(endpoint_bytes),
                );
                return status;
            }
            sw.write_field(socket_host::ADDRINFO, ai);
            legacy::init_tcp(legacy::raw_loop(loop_), uv);
            legacy::set_tcp_nodelay(uv, 1);
        } else {
            legacy::init_pipe(legacy::raw_loop(loop_), uv, 0);
        }
        sw.write_field(socket_host::STREAM, uv);
        legacy::set_handle_data(uv, sw.as_ptr());
        sw.write_field(socket_host::CALLBACK, None::<Connection>);
        sw.write_field(socket_host::CLOSE_CALLBACK, None::<Close>);
        sw.write_field(socket_host::EVENTS, ptr::null_mut::<q::Queue>());
        sw.write_field(socket_host::DATA, ptr::null_mut::<c_void>());
        0
    }
}
fn append_port(sw: LiveSocketWatcher<'_>, port: u16) {
    // SAFETY: `sw` holds a `socket_host::ADDRESS_SIZE`-byte address buffer at `socket_host::ADDRESS`.
    unsafe {
        let addr = sw.addr_ptr();
        let len = length(addr);
        let buf = core::slice::from_raw_parts_mut(addr, socket_host::ADDRESS_SIZE);
        let _ = append_port_into(buf, len, port);
    }
}
fn start_live(sw: LiveSocketWatcher<'_>, backlog: i32, cb: Connection) -> i32 {
    sw.write_field(socket_host::CALLBACK, Some(cb));
    // SAFETY: `sw` is an initialized `SocketWatcher` on the event loop thread.
    unsafe {
        let mut result = socket_host::INVALID;
        let uv = sw.uv_ptr();
        let addr = sw.addr_ptr();
        let handle = sw.read_field::<*mut c_void>(socket_host::STREAM);
        if legacy::handle_kind(handle) == socket_host::TCP_TYPE {
            let mut ai = sw.read_field::<*mut c_void>(socket_host::ADDRINFO);
            while !ai.is_null() {
                result = legacy::bind_tcp(uv, legacy::socket_address(ai), 0);
                if result == 0 {
                    result = legacy::listen_stream(handle, backlog, legacy::socket_connection);
                    if result == 0 {
                        append_port(sw, legacy::socket_port(uv));
                        break;
                    }
                }
                ai = legacy::next_socket_address(ai);
            }
            legacy::free_addresses(sw.read_field(socket_host::ADDRINFO));
        } else {
            result = legacy::bind_pipe(uv, addr, length(addr), socket_host::NO_TRUNCATE as u32);
            if result == socket_host::ACCESS || result == socket_host::IN_USE {
                let loop_ = legacy::handle_loop_owner(handle);
                let mut stream_scratch = [0u64; 58];
                let mut req_scratch = [0u64; 12];
                let addr_bytes = core::ffi::CStr::from_ptr(addr.cast()).to_bytes();
                if !alive(
                    loop_,
                    addr,
                    stream_scratch.as_mut_ptr().cast(),
                    req_scratch.as_mut_ptr().cast(),
                ) {
                    let removed = os_remove(addr);
                    if removed != 0 {
                        super::libuv_proc::retired::log_socket_event(
                            super::libuv_proc::retired::SocketLogEvent::RemoveStaleFailed {
                                addr: addr_bytes,
                                status: removed,
                            },
                        );
                    } else {
                        let uv_loop = legacy::handle_loop(uv);
                        let mut closed = false;
                        let closed_ptr = ptr::addr_of_mut!(closed);
                        legacy::set_handle_data(uv, closed_ptr.cast());
                        legacy::close_handle(uv, Some(legacy::socket_retry_closed));
                        until(-1, || closed_ptr.read());
                        legacy::init_pipe(uv_loop, uv, 0);
                        sw.write_field(socket_host::STREAM, uv);
                        legacy::set_handle_data(uv, sw.as_ptr());
                        result = legacy::bind_pipe(
                            uv,
                            addr,
                            length(addr),
                            socket_host::NO_TRUNCATE as u32,
                        );
                    }
                } else {
                    super::libuv_proc::retired::log_socket_event(
                        super::libuv_proc::retired::SocketLogEvent::AlreadyInUse(addr_bytes),
                    );
                }
            }
            if result == 0 {
                result = legacy::listen_stream(
                    sw.read_field(socket_host::STREAM),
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
fn accept_live(sw: LiveSocketWatcher<'_>, s: *mut c_void) -> i32 {
    // SAFETY: `sw` is a listening `SocketWatcher` and `s` is writable `Stream` storage.
    unsafe {
        let parent = sw.read_field::<*mut c_void>(socket_host::STREAM);
        let client = s.byte_add(stream_host::UV);
        let loop_ = legacy::handle_loop(sw.uv_ptr());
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
        if let Some(st) = stream::LiveStream::from_raw(s) {
            stream::init_live(ptr::null_mut(), st, -1, client);
        }
        0
    }
}
fn close_live(sw: LiveSocketWatcher<'_>, cb: Option<Close>) {
    sw.write_field(socket_host::CLOSE_CALLBACK, cb);
    // SAFETY: `sw` is an initialized `SocketWatcher` on the event loop thread.
    unsafe {
        legacy::close_handle(
            sw.read_field(socket_host::STREAM),
            Some(legacy::socket_closed),
        );
    }
}
unsafe extern "C" fn event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding `SocketWatcher` and `argv[1]` status.
    unsafe {
        let Some(sw) = LiveSocketWatcher::from_raw(*argv) else {
            return;
        };
        let cb = sw.read_field::<Connection>(socket_host::CALLBACK);
        cb(
            sw.as_ptr(),
            *argv.add(1) as usize as i32,
            sw.read_field(socket_host::DATA),
        );
    }
}
pub(crate) unsafe fn handle_socket_connection(handle: *mut c_void, status: i32) {
    // SAFETY: Invoked by libuv when a client connects to `handle`.
    unsafe {
        let Some(sw) = LiveSocketWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let queue = sw.read_field::<*mut q::Queue>(socket_host::EVENTS);
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = sw.as_ptr();
        argv[1] = status as usize as *mut c_void;
        if queue.is_null() {
            event_native(argv.as_mut_ptr());
        } else {
            q::reovim_multiqueue_put_event(
                queue,
                q::Event {
                    handler: Some(event_native),
                    argv,
                },
            );
        }
    }
}
pub(crate) unsafe fn handle_socket_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the socket handle finishes closing.
    unsafe {
        let Some(sw) = LiveSocketWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if let Some(cb) = sw.read_field::<Option<Close>>(socket_host::CLOSE_CALLBACK) {
            cb(sw.as_ptr(), sw.read_field(socket_host::DATA));
        }
    }
}
pub(crate) unsafe fn handle_socket_connect_complete(req: *mut c_void, status: i32) {
    // SAFETY: Invoked by libuv once a connect request completes with `req->data` pointing to status.
    unsafe {
        let ret = legacy::request_data(req).cast::<i32>();
        *ret = status;
        if status != 0 {
            let handle = legacy::connect_stream(req);
            if let Some(st) = stream::LiveStream::from_raw(legacy::handle_data(handle)) {
                stream::may_close_live(st);
            }
        }
    }
}
unsafe extern "C" fn closed_native(_s: *mut c_void, data: *mut c_void) {
    // SAFETY: `data` points to the stack-local `is_closed` bool drained before returning.
    unsafe {
        *data.cast::<bool>() = true;
    }
}
pub(crate) unsafe fn handle_socket_retry_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv when a retry pipe handle finishes closing.
    unsafe {
        *legacy::handle_data(handle).cast::<bool>() = true;
    }
}
unsafe fn connect(
    loop_: *mut c_void,
    s: *mut c_void,
    tcp: bool,
    address: *const u8,
    timeout: i32,
    error: *mut *const u8,
    req: *mut c_void,
) -> bool {
    // SAFETY: Caller passes valid `Loop`, `Stream`, NUL-terminated `address`, `error`, and `req`.
    unsafe {
        let mut status = 1i32;
        let status_ptr = ptr::addr_of_mut!(status);
        legacy::set_request_data(req, status_ptr.cast());
        let mut info = ptr::null_mut();
        let mut addr = ptr::null_mut();
        let mut success = false;
        if tcp {
            addr = reovim_xstrdup(address);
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
                if let Some(st) = stream::LiveStream::from_raw(s) {
                    stream::init_live(ptr::null_mut(), st, -1, uv);
                }
                let mut is_closed = false;
                let closed_ptr = ptr::addr_of_mut!(is_closed);
                write(
                    s,
                    stream_host::INTERNAL_CLOSE_CB,
                    Some(closed_native as Close),
                );
                write(s, stream_host::INTERNAL_DATA, closed_ptr);
                *status_ptr = 1;
                until(timeout as i64, || status_ptr.read() != 1);
                if status_ptr.read() == 0 {
                    success = true;
                    break;
                }
                if let Some(st) = stream::LiveStream::from_raw(s) {
                    stream::may_close_live(st);
                }
                until(-1, || closed_ptr.read());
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
        reovim_xfree(addr.cast());
        legacy::free_addresses(info);
        success
    }
}
unsafe fn alive(loop_: *mut c_void, addr: *const u8, s: *mut c_void, req: *mut c_void) -> bool {
    // SAFETY: Caller passes valid `Loop`, NUL-terminated `addr`, `READ_SIZE` scratch `s`, and `req`.
    unsafe {
        ptr::write_bytes(s.cast::<u8>(), 0, socket_host::READ_SIZE);
        let mut error = ptr::null();
        if !connect(loop_, s, false, addr, 500, &mut error, req) {
            return false;
        }
        let mut is_closed = false;
        let closed_ptr = ptr::addr_of_mut!(is_closed);
        write(
            s,
            stream_host::INTERNAL_CLOSE_CB,
            Some(closed_native as Close),
        );
        write(s, stream_host::INTERNAL_DATA, closed_ptr);
        if let Some(st) = stream::LiveStream::from_raw(s) {
            stream::may_close_live(st);
        }
        until(-1, || closed_ptr.read());
        true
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
        unsafe { connect(loop_, s, tcp, address, timeout, error, request) }
    })
}

macro_rules! export {
    (shim $name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native layout/scratch and callback payloads remain live until completion and close.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this socket shim.
            unsafe { $kernel($($arg),*) }
        }
    };
    (helper $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub unsafe fn $helper($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the socket helper contract.
            unsafe { $kernel($($arg),*) }
        }
    };
    (init $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void, w: *mut c_void, endpoint: *const u8) -> i32, {
            // SAFETY: Caller passes valid `Loop`, writable `SocketWatcher`, and NUL-terminated `endpoint`.
            match unsafe { LiveSocketWatcher::from_raw(w) } {
                Some(sw) => $kernel(loop_, sw, endpoint),
                None => socket_host::INVALID,
            }
        });
        pub use $entry as $helper;
    };
    (op_ret $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $default:expr) => {
        export!(@emit $c_name, $entry, (w: *mut c_void $(, $arg: $ty)*) -> $ret, {
            // SAFETY: Caller passes a live initialized `SocketWatcher` on the event loop thread.
            match unsafe { LiveSocketWatcher::from_raw(w) } {
                Some(sw) => $kernel(sw $(, $arg)*),
                None => $default,
            }
        });
        pub use $entry as $helper;
    };
    (op_void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(@emit $c_name, $entry, (w: *mut c_void $(, $arg: $ty)*) -> (), {
            // SAFETY: Caller passes a live initialized `SocketWatcher` on the event loop thread.
            if let Some(sw) = unsafe { LiveSocketWatcher::from_raw(w) } {
                $kernel(sw $(, $arg)*);
            }
        });
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        export!(@emit $c_name, $entry, ($($arg: $ty),*) -> $ret, {
            // SAFETY: Caller upholds the `# Safety` contract for this socket entry point.
            unsafe { $kernel($($arg),*) }
        });
        pub use $entry as $helper;
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C socket entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
export!(entry "socket_address_tcp_host_end", entry_socket_address_tcp_host_end, reovim_event_socket_socket_address_tcp_host_end, host_end, (address: *mut u8) -> *mut u8);
export!(init "socket_watcher_init", entry_socket_watcher_init, reovim_event_socket_socket_watcher_init, init_live);
export!(op_ret "socket_watcher_start", entry_socket_watcher_start, reovim_event_socket_socket_watcher_start, start_live, (backlog: i32, cb: Connection) -> i32, socket_host::INVALID);
export!(op_ret "socket_watcher_accept", entry_socket_watcher_accept, reovim_event_socket_socket_watcher_accept, accept_live, (s: *mut c_void) -> i32, socket_host::INVALID);
export!(op_void "socket_watcher_close", entry_socket_watcher_close, reovim_event_socket_socket_watcher_close, close_live, (cb: Option<Close>));
export!(shim reovim_event_socket_alive, alive, (loop_: *mut c_void, addr: *const u8, s: *mut c_void, req: *mut c_void) -> bool);
export!(shim reovim_event_socket_connection_cb, handle_socket_connection, (handle: *mut c_void, status: i32) -> ());
export!(helper reovim_event_socket_connect, connect, (loop_: *mut c_void, s: *mut c_void, tcp: bool, address: *const u8, timeout: i32, error: *mut *const u8, req: *mut c_void) -> bool);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_host_port_colon_handles_tcp_ipv6_unix_and_windows_drives() {
        assert_eq!(find_host_port_colon(b"127.0.0.1:6666"), Some(9));
        assert_eq!(find_host_port_colon(b"[::1]:8080"), Some(5));
        assert_eq!(find_host_port_colon(b":6666"), None);
        assert_eq!(find_host_port_colon(b"/tmp/nvim.sock"), None);
        assert_eq!(find_host_port_colon(br"C:\Users\nvim.pipe"), None);
        assert_eq!(find_host_port_colon(b"C:/Users/nvim.pipe"), None);
        assert!(is_tcp_address(b"127.0.0.1:6666"));
        assert!(is_tcp_address(b"[::1]:8080"));
        assert!(!is_tcp_address(b"/tmp/nvim.sock"));
        assert!(!is_tcp_address(br"C:\Users\nvim.pipe"));
    }

    #[test]
    fn append_port_into_formats_and_truncates_safely() {
        let mut buf = [0u8; 32];
        buf[..9].copy_from_slice(b"127.0.0.1");
        let n = append_port_into(&mut buf, 9, 6666);
        assert_eq!(&buf[..n], b"127.0.0.1:6666");
        assert_eq!(buf[n], 0);

        let mut small = [0u8; 6];
        small[..2].copy_from_slice(b"::");
        let n = append_port_into(&mut small, 2, 65535);
        assert_eq!(&small[..n], b":::65");
        assert_eq!(small[n], 0);
    }
}
