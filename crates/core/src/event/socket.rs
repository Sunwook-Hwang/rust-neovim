//! Socket controller and callbacks own retries, queues and close waiting.
use super::{
    loop_state,
    multiqueue::{Queue, put_or_run},
    socket_host,
    stream::{self, StreamId},
};
use crate::runtime_rs::uv::{
    error::UvError,
    fs,
    legacy::{self, StreamHandle},
};
use core::{
    cell::{Cell, UnsafeCell},
    ffi::{CStr, c_void},
    mem::{MaybeUninit, offset_of},
    ptr,
};
use std::rc::Rc;
type Connection = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
type Close = unsafe extern "C" fn(*mut c_void, *mut c_void);

#[repr(C)]
pub(crate) struct NativeSocketWatcher {
    address: [Cell<u8>; socket_host::ADDRESS_SIZE],
    uv: UnsafeCell<[MaybeUninit<u8>; 264]>,
    addrinfo: Cell<*mut c_void>,
    _pad: [MaybeUninit<u8>; 8],
    stream: Cell<*mut c_void>,
    data: Cell<*mut c_void>,
    callback: Cell<Option<Connection>>,
    close_callback: Cell<Option<Close>>,
    events: Cell<Option<Queue>>,
}

const _: () = {
    assert!(core::mem::size_of::<NativeSocketWatcher>() == 576);
    assert!(offset_of!(NativeSocketWatcher, address) == socket_host::ADDRESS);
    assert!(offset_of!(NativeSocketWatcher, uv) == socket_host::UV);
    assert!(offset_of!(NativeSocketWatcher, addrinfo) == socket_host::ADDRINFO);
    assert!(offset_of!(NativeSocketWatcher, stream) == socket_host::STREAM);
    assert!(offset_of!(NativeSocketWatcher, data) == socket_host::DATA);
    assert!(offset_of!(NativeSocketWatcher, callback) == socket_host::CALLBACK);
    assert!(offset_of!(NativeSocketWatcher, close_callback) == socket_host::CLOSE_CALLBACK);
    assert!(offset_of!(NativeSocketWatcher, events) == socket_host::EVENTS);
};

mod sealed {
    use super::NativeSocketWatcher;
    use core::{ffi::c_void, ptr::NonNull};

    /// Borrowed typed handle over a live native `SocketWatcher`.
    #[derive(Clone, Copy)]
    pub(crate) struct LiveSocketWatcher<'a> {
        inner: &'a NativeSocketWatcher,
    }

    impl<'a> LiveSocketWatcher<'a> {
        /// # Safety
        /// If non-null, `ptr` must point to a live `NativeSocketWatcher` for `'a`.
        #[inline(always)]
        pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
            NonNull::new(ptr.cast::<NativeSocketWatcher>()).map(|p| Self {
                // SAFETY: Caller guarantees `ptr` points to a live `NativeSocketWatcher` for `'a`.
                inner: unsafe { &*p.as_ptr() },
            })
        }

        #[inline(always)]
        pub(crate) const fn raw(self) -> &'a NativeSocketWatcher {
            self.inner
        }
    }
}
pub(crate) use sealed::LiveSocketWatcher;

impl<'a> LiveSocketWatcher<'a> {
    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        ptr::from_ref(self.raw()).cast_mut().cast()
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        self.raw().uv.get().cast()
    }

    pub(crate) fn copy_address(self) -> [u8; socket_host::ADDRESS_SIZE] {
        core::array::from_fn(|i| self.raw().address[i].get())
    }

    fn store_address(self, buf: &[u8; socket_host::ADDRESS_SIZE]) {
        for (dst, &byte) in self.raw().address.iter().zip(buf.iter()) {
            dst.set(byte);
        }
    }

    #[inline(always)]
    pub(crate) fn stream(self) -> *mut c_void {
        self.raw().stream.get()
    }

    #[inline(always)]
    pub(crate) fn addrinfo(self) -> *mut c_void {
        self.raw().addrinfo.get()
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

fn is_valid_tcp_port(port_bytes: &[u8]) -> bool {
    let (parsed, _consumed, ok) = reovim_base::text::try_getdigits_bytes(port_bytes);
    ok && (0..=65535).contains(&parsed)
}

fn copy_address_into(buf: &mut [u8; socket_host::ADDRESS_SIZE], src: &[u8]) -> usize {
    let n = src.len().min(buf.len() - 1);
    buf[..n].copy_from_slice(&src[..n]);
    buf[n] = 0;
    n
}

fn split_host_port(address: &CStr) -> Option<(Vec<u8>, usize)> {
    let index = address.to_bytes().iter().rposition(|&b| b == b':')?;
    let mut host_port = address.to_bytes_with_nul().to_vec();
    host_port[index] = 0;
    Some((host_port, index))
}

fn remove_stale_pipe_socket(addr: &CStr) -> bool {
    let removed = UvError::status(fs::unlink(addr));
    if removed != 0 {
        super::libuv_proc::retired::log_socket_event(
            super::libuv_proc::retired::SocketLogEvent::RemoveStaleFailed {
                addr: addr.to_bytes(),
                status: removed,
            },
        );
        return false;
    }
    true
}

fn parent_dir_missing(buf: &mut [u8; socket_host::ADDRESS_SIZE]) -> bool {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let tail_len =
        reovim_base::paths::tail_bytes(&buf[..len], reovim_base::paths::HOST_PATH_FLAGS, |b| {
            b.is_ascii_alphabetic()
        })
        .len();
    let dir_end = len - tail_len;
    buf[dir_end] = 0;
    let dir = CStr::from_bytes_until_nul(&buf[..=dir_end]).unwrap_or(c"");
    fs::stat(dir).is_err()
}
fn until(ms: i64, mut done: impl FnMut() -> bool) {
    let mut remaining = ms;
    let mut before = if ms > 0 {
        reovim_base::uv_native::os::uv_hrtime()
    } else {
        0
    };
    while !done() {
        loop_state::poll_main_loop(remaining);
        if remaining == 0 {
            break;
        }
        if remaining > 0 {
            let now = reovim_base::uv_native::os::uv_hrtime();
            remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
            before = now;
            if remaining <= 0 {
                break;
            }
        }
    }
}
fn init_live(loop_: *mut c_void, sw: LiveSocketWatcher<'_>, endpoint: &CStr) -> i32 {
    let endpoint_bytes = endpoint.to_bytes();
    let uv = sw.uv_ptr();
    let mut buf = [0u8; socket_host::ADDRESS_SIZE];
    let (tcp_colon, host_ptr, port_ptr) = {
        let buf = &mut buf;
        let n = copy_address_into(buf, endpoint_bytes);
        let tcp_colon = find_host_port_colon(&buf[..n]);
        if let Some(colon_idx) = tcp_colon {
            let port_bytes = &buf[colon_idx + 1..n];
            if !is_valid_tcp_port(port_bytes) {
                sw.store_address(buf);
                super::libuv_proc::retired::log_socket_event(
                    super::libuv_proc::retired::SocketLogEvent::InvalidPort(port_bytes),
                );
                return socket_host::INVALID;
            }
            buf[colon_idx] = 0;
            let port_ptr = if colon_idx + 1 == n {
                ptr::null()
            } else {
                buf[colon_idx + 1..].as_ptr()
            };
            (tcp_colon, buf.as_ptr(), port_ptr)
        } else {
            (None, buf.as_ptr(), ptr::null())
        }
    };
    sw.store_address(&buf);
    let raw = sw.raw();
    // SAFETY: Caller passes valid `Loop` and live `SocketWatcher`; `buf` holds NUL-terminated host/port.
    let status = unsafe {
        if tcp_colon.is_some() {
            match legacy::resolve_socket(legacy::raw_loop(loop_), host_ptr, port_ptr, false) {
                Err(status) => status,
                Ok(ai) => {
                    raw.addrinfo.set(ai);
                    legacy::init_tcp(legacy::raw_loop(loop_), uv);
                    legacy::set_tcp_nodelay(uv, 1);
                    legacy::set_handle_data(uv, sw.as_ptr());
                    0
                }
            }
        } else {
            legacy::init_pipe(legacy::raw_loop(loop_), uv, 0);
            legacy::set_handle_data(uv, sw.as_ptr());
            0
        }
    };
    if status != 0 {
        super::libuv_proc::retired::log_socket_event(
            super::libuv_proc::retired::SocketLogEvent::HostLookupFailed(endpoint_bytes),
        );
        return status;
    }
    raw.stream.set(uv);
    raw.callback.set(None);
    raw.close_callback.set(None);
    raw.events.set(None);
    raw.data.set(ptr::null_mut());
    0
}
fn append_port(sw: LiveSocketWatcher<'_>, port: u16) {
    let mut buf = sw.copy_address();
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let _ = append_port_into(&mut buf, len, port);
    sw.store_address(&buf);
}
fn start_live(sw: LiveSocketWatcher<'_>, backlog: i32, cb: Connection) -> i32 {
    let raw = sw.raw();
    raw.callback.set(Some(cb));
    let uv = sw.uv_ptr();
    let handle = raw.stream.get();
    let addr_buf = sw.copy_address();
    let addr_owned = std::ffi::CString::new(
        CStr::from_bytes_until_nul(&addr_buf)
            .unwrap_or(c"")
            .to_bytes(),
    )
    .unwrap_or_default();
    let addr_cstr = addr_owned.as_c_str();
    let addr_bytes = addr_cstr.to_bytes();
    // SAFETY: `sw` is an initialized `SocketWatcher` on the event loop thread.
    let mut result = unsafe {
        let mut result = socket_host::INVALID;
        if legacy::handle_kind(handle) == socket_host::TCP_TYPE {
            let head = raw.addrinfo.get();
            for addr in legacy::iter_addresses(head) {
                result = legacy::bind_tcp(uv, addr, 0);
                if result == 0 {
                    result = legacy::listen_stream(handle, backlog, legacy::socket_connection);
                    if result == 0 {
                        append_port(sw, legacy::socket_port(uv));
                        break;
                    }
                }
            }
            legacy::free_addresses(head);
        } else {
            result = legacy::bind_pipe(
                uv,
                addr_cstr.as_ptr().cast(),
                addr_bytes.len(),
                socket_host::NO_TRUNCATE as u32,
            );
            if result == socket_host::ACCESS || result == socket_host::IN_USE {
                if !is_alive(addr_cstr) {
                    if remove_stale_pipe_socket(addr_cstr) {
                        let uv_loop = legacy::handle_loop(uv);
                        let closed = Cell::new(false);
                        legacy::set_handle_data(uv, closed.as_ptr().cast());
                        legacy::close_handle(uv, Some(legacy::socket_retry_closed));
                        until(-1, || closed.get());
                        legacy::init_pipe(uv_loop, uv, 0);
                        raw.stream.set(uv);
                        legacy::set_handle_data(uv, sw.as_ptr());
                        result = legacy::bind_pipe(
                            uv,
                            addr_cstr.as_ptr().cast(),
                            addr_bytes.len(),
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
                result =
                    legacy::listen_stream(raw.stream.get(), backlog, legacy::socket_connection);
            }
        }
        result
    };
    assert!(result <= 0);
    if result == socket_host::ACCESS {
        // The address stays cut to its directory, whether that exists or not.
        let mut address = sw.copy_address();
        let missing = parent_dir_missing(&mut address);
        sw.store_address(&address);
        if missing {
            result = socket_host::NO_ENTRY;
        }
    }
    result
}
fn accept_live(sw: LiveSocketWatcher<'_>) -> Result<StreamId, i32> {
    let parent = sw.raw().stream.get();
    // SAFETY: `sw` is a listening `SocketWatcher`, and `parent` is its pipe or socket.
    let client = unsafe {
        let tcp = legacy::handle_kind(parent) == socket_host::TCP_TYPE;
        StreamHandle::accept(parent, tcp)
    };
    client
        .map(|client| stream::add(client, None))
        .map_err(|error| error.0)
}
fn close_live(sw: LiveSocketWatcher<'_>, cb: Option<Close>) {
    let raw = sw.raw();
    raw.close_callback.set(cb);
    // SAFETY: `sw` is an initialized `SocketWatcher` on the event loop thread.
    unsafe {
        legacy::close_handle(raw.stream.get(), Some(legacy::socket_closed));
    }
}
/// # Safety
/// `watcher` is null or a live `SocketWatcher`.
unsafe fn connection_event(watcher: *mut c_void, status: i32) {
    // SAFETY: As above; the callback was given to the watcher with its data.
    unsafe {
        if let Some(sw) = LiveSocketWatcher::from_raw(watcher)
            && let Some(cb) = sw.raw().callback.get()
        {
            cb(watcher, status, sw.raw().data.get());
        }
    }
}
pub(crate) unsafe fn handle_socket_connection(handle: *mut c_void, status: i32) {
    // SAFETY: Invoked by libuv when a client connects to `handle`.
    unsafe {
        let Some(sw) = LiveSocketWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let watcher = sw.as_ptr();
        put_or_run(sw.raw().events.get(), move || {
            connection_event(watcher, status);
        });
    }
}
pub(crate) unsafe fn handle_socket_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the socket handle finishes closing.
    unsafe {
        let Some(sw) = LiveSocketWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if let Some(cb) = sw.raw().close_callback.get() {
            cb(sw.as_ptr(), sw.raw().data.get());
        }
    }
}
pub(crate) unsafe fn handle_socket_retry_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv when a retry pipe handle finishes closing.
    unsafe {
        (*legacy::handle_data(handle).cast::<Cell<bool>>()).set(true);
    }
}
/// Connects to a server, and waits until that is done: for `timeout` milliseconds at each address of a host.
pub fn connect(tcp: bool, address: &CStr, timeout: i32) -> Result<StreamId, &'static CStr> {
    const REFUSED: &CStr = c"connection refused";
    if !tcp {
        return StreamHandle::pipe()
            .ok()
            .and_then(|pipe| connected(pipe, timeout, |done| pipe.connect_pipe(address, done)))
            .ok_or(REFUSED);
    }
    let Some((host_port, index)) = split_host_port(address) else {
        return Err(c"tcp address must be host:port");
    };
    let (host, port) = host_port.split_at(index + 1);
    let name = |bytes| CStr::from_bytes_until_nul(bytes).unwrap_or(c"");
    legacy::resolve_stream_addresses(name(host), name(port))
        .map_err(|_| c"failed to lookup host or port")?
        .into_iter()
        .find_map(|address| {
            let socket = StreamHandle::tcp().ok()?;
            connected(socket, timeout, |done| socket.connect_tcp(address, done))
        })
        .ok_or(REFUSED)
}
/// The stream over `handle` once `connect` succeeded. Otherwise the handle is closed, and None.
fn connected(
    handle: StreamHandle,
    timeout: i32,
    connect: impl FnOnce(Box<dyn FnOnce(i32)>) -> i32,
) -> Option<StreamId> {
    let stream = stream::add(handle, None);
    let status = Rc::new(Cell::new(1i32));
    let closed = closed_flag(stream);
    let answer = status.clone();
    // Nothing was started when this fails, so the wait for the answer ends with the timeout.
    connect(Box::new(move |status| {
        answer.set(status);
        if status != 0 {
            stream::may_close(Some(stream));
        }
    }));
    until(timeout as i64, || status.get() != 1);
    if status.get() == 0 {
        stream.forget_on_closed();
        return Some(stream);
    }
    stream::may_close(Some(stream));
    until(-1, || closed.get());
    None
}
/// Is set when `stream` is closed.
fn closed_flag(stream: StreamId) -> Rc<Cell<bool>> {
    let closed = Rc::new(Cell::new(false));
    let told = closed.clone();
    stream.on_closed(move || told.set(true));
    closed
}
/// Whether a server answers at the pipe `address`.
fn is_alive(address: &CStr) -> bool {
    let Ok(stream) = connect(false, address, 500) else {
        return false;
    };
    let closed = closed_flag(stream);
    stream::may_close(Some(stream));
    until(-1, || closed.get());
    true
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
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C socket entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}

/// # Safety
/// Retains Neovim's C `socket_address_tcp_host_end` entry point contract.
pub unsafe extern "C" fn entry_socket_address_tcp_host_end(address: *mut u8) -> *mut u8 {
    if address.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes null or a valid NUL-terminated address buffer.
    let bytes = unsafe { CStr::from_ptr(address.cast()) }.to_bytes();
    match find_host_port_colon(bytes) {
        Some(i) => address.wrapping_add(i),
        None => ptr::null_mut(),
    }
}
pub use entry_socket_address_tcp_host_end as reovim_event_socket_socket_address_tcp_host_end;

/// # Safety
/// Retains Neovim's C `socket_watcher_init` entry point contract.
pub unsafe extern "C" fn entry_socket_watcher_init(
    loop_: *mut c_void,
    w: *mut c_void,
    endpoint: *const u8,
) -> i32 {
    if endpoint.is_null() {
        return socket_host::INVALID;
    }
    // SAFETY: Caller passes valid `Loop`, writable `SocketWatcher`, and NUL-terminated `endpoint`.
    let (Some(sw), endpoint) = (unsafe {
        (
            LiveSocketWatcher::from_raw(w),
            CStr::from_ptr(endpoint.cast()),
        )
    }) else {
        return socket_host::INVALID;
    };
    init_live(loop_, sw, endpoint)
}
pub use entry_socket_watcher_init as reovim_event_socket_socket_watcher_init;

export!(op_ret "socket_watcher_start", entry_socket_watcher_start, reovim_event_socket_socket_watcher_start, start_live, (backlog: i32, cb: Connection) -> i32, socket_host::INVALID);

/// The next client of the watcher as a stream, or the error of libuv.
///
/// # Safety
/// `w` is null or a listening `SocketWatcher`.
pub unsafe fn accept(w: *mut c_void) -> Result<StreamId, i32> {
    // SAFETY: as above.
    unsafe { LiveSocketWatcher::from_raw(w) }.map_or(Err(socket_host::INVALID), accept_live)
}

export!(op_void "socket_watcher_close", entry_socket_watcher_close, reovim_event_socket_socket_watcher_close, close_live, (cb: Option<Close>));

export!(shim reovim_event_socket_connection_cb, handle_socket_connection, (handle: *mut c_void, status: i32) -> ());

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

    #[test]
    fn port_and_address_helpers_validate_and_split_safely() {
        assert!(is_valid_tcp_port(b""));
        assert!(is_valid_tcp_port(b"0"));
        assert!(is_valid_tcp_port(b"65535"));
        assert!(!is_valid_tcp_port(b"65536"));
        assert!(!is_valid_tcp_port(b"-1"));

        let mut buf = [0u8; socket_host::ADDRESS_SIZE];
        let n = copy_address_into(&mut buf, b"127.0.0.1:6666");
        assert_eq!(&buf[..n], b"127.0.0.1:6666");
        assert_eq!(buf[n], 0);

        let (split, idx) = split_host_port(c"127.0.0.1:6666").expect("host:port");
        assert_eq!(&split[..idx], b"127.0.0.1");
        assert_eq!(&split[idx + 1..], b"6666\0");
        assert!(split_host_port(c"/tmp/nvim.sock").is_none());
    }
}
