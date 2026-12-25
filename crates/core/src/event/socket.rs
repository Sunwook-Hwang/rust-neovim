//! Socket controller and callbacks own retries, queues and close waiting.
use super::{
    loop_state::{self, read, write},
    multiqueue as q, socket_host, stream, stream_host,
};
use crate::runtime_rs::uv::{error::UvError, fs, legacy};
use core::{
    cell::Cell,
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
    fn address_buf_mut(&mut self) -> &mut [u8; socket_host::ADDRESS_SIZE] {
        // SAFETY: `LiveSocketWatcher<'a>` guarantees `self.ptr` is a live `SocketWatcher`
        // owning a writable `ADDRESS_SIZE`-byte address buffer at `socket_host::ADDRESS`.
        unsafe { &mut *self.addr_ptr().cast::<[u8; socket_host::ADDRESS_SIZE]>() }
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
fn init_live(loop_: *mut c_void, mut sw: LiveSocketWatcher<'_>, endpoint: &CStr) -> i32 {
    let endpoint_bytes = endpoint.to_bytes();
    let uv = sw.uv_ptr();
    let (tcp_colon, host_ptr, port_ptr) = {
        let buf = sw.address_buf_mut();
        let n = copy_address_into(buf, endpoint_bytes);
        let tcp_colon = find_host_port_colon(&buf[..n]);
        if let Some(colon_idx) = tcp_colon {
            let port_bytes = &buf[colon_idx + 1..n];
            if !is_valid_tcp_port(port_bytes) {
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
    // SAFETY: Caller passes valid `Loop` and live `SocketWatcher`; `buf` holds NUL-terminated host/port.
    let status = unsafe {
        if tcp_colon.is_some() {
            let mut ai = ptr::null_mut();
            let status =
                legacy::resolve_socket(legacy::raw_loop(loop_), host_ptr, port_ptr, false, &mut ai);
            if status != 0 {
                status
            } else {
                sw.write_field(socket_host::ADDRINFO, ai);
                legacy::init_tcp(legacy::raw_loop(loop_), uv);
                legacy::set_tcp_nodelay(uv, 1);
                legacy::set_handle_data(uv, sw.as_ptr());
                0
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
    sw.write_field(socket_host::STREAM, uv);
    sw.write_field(socket_host::CALLBACK, None::<Connection>);
    sw.write_field(socket_host::CLOSE_CALLBACK, None::<Close>);
    sw.write_field(socket_host::EVENTS, ptr::null_mut::<q::Queue>());
    sw.write_field(socket_host::DATA, ptr::null_mut::<c_void>());
    0
}
fn append_port(mut sw: LiveSocketWatcher<'_>, port: u16) {
    let buf = sw.address_buf_mut();
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let _ = append_port_into(buf, len, port);
}
fn start_live(mut sw: LiveSocketWatcher<'_>, backlog: i32, cb: Connection) -> i32 {
    sw.write_field(socket_host::CALLBACK, Some(cb));
    let uv = sw.uv_ptr();
    let handle = sw.read_field::<*mut c_void>(socket_host::STREAM);
    let addr_owned = std::ffi::CString::new(
        CStr::from_bytes_until_nul(sw.address_buf_mut())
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
            result = legacy::bind_pipe(
                uv,
                addr_cstr.as_ptr().cast(),
                addr_bytes.len(),
                socket_host::NO_TRUNCATE as u32,
            );
            if result == socket_host::ACCESS || result == socket_host::IN_USE {
                let loop_ = legacy::handle_loop_owner(handle);
                let mut stream_scratch =
                    [0u64; socket_host::READ_SIZE / core::mem::size_of::<u64>()];
                let mut req_scratch = [0u64; 12];
                let is_alive = stream::LiveStream::from_raw(stream_scratch.as_mut_ptr().cast())
                    .is_some_and(|st| {
                        alive_live(loop_, addr_cstr, st, req_scratch.as_mut_ptr().cast())
                    });
                if !is_alive {
                    if remove_stale_pipe_socket(addr_cstr) {
                        let uv_loop = legacy::handle_loop(uv);
                        let closed = Cell::new(false);
                        legacy::set_handle_data(uv, closed.as_ptr().cast());
                        legacy::close_handle(uv, Some(legacy::socket_retry_closed));
                        until(-1, || closed.get());
                        legacy::init_pipe(uv_loop, uv, 0);
                        sw.write_field(socket_host::STREAM, uv);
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
                result = legacy::listen_stream(
                    sw.read_field(socket_host::STREAM),
                    backlog,
                    legacy::socket_connection,
                );
            }
        }
        result
    };
    assert!(result <= 0);
    if result == socket_host::ACCESS && parent_dir_missing(sw.address_buf_mut()) {
        result = socket_host::NO_ENTRY;
    }
    result
}
fn accept_live(sw: LiveSocketWatcher<'_>, st: stream::LiveStream<'_>) -> i32 {
    let parent = sw.read_field::<*mut c_void>(socket_host::STREAM);
    let client = st.uv_ptr();
    // SAFETY: `sw` is a listening `SocketWatcher` and `st` is live writable `Stream` storage.
    let status = unsafe {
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
        }
        status
    };
    if status != 0 {
        return status;
    }
    stream::init_live(ptr::null_mut(), st, -1, client);
    0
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
    // SAFETY: Invoked by libuv once a connect request completes with `req->data` pointing to `Cell<i32>`.
    unsafe {
        let ret = legacy::request_data(req).cast::<Cell<i32>>();
        (*ret).set(status);
        if status != 0 {
            let handle = legacy::connect_stream(req);
            if let Some(st) = stream::LiveStream::from_raw(legacy::handle_data(handle)) {
                stream::may_close_live(st);
            }
        }
    }
}
unsafe extern "C" fn closed_native(_s: *mut c_void, data: *mut c_void) {
    if !data.is_null() {
        // SAFETY: `data` points to the stack-local `Cell<bool>` drained before returning.
        unsafe { &*data.cast::<Cell<bool>>() }.set(true);
    }
}
pub(crate) unsafe fn handle_socket_retry_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv when a retry pipe handle finishes closing.
    unsafe {
        (*legacy::handle_data(handle).cast::<Cell<bool>>()).set(true);
    }
}
fn connect_live(
    loop_: *mut c_void,
    st: stream::LiveStream<'_>,
    tcp: bool,
    address: &CStr,
    timeout: i32,
    req: *mut c_void,
) -> Result<(), &'static CStr> {
    let status = Cell::new(1i32);
    let mut info = ptr::null_mut();
    let mut error: Option<&'static CStr> = None;
    let host_port = if tcp {
        match split_host_port(address) {
            Some(pair) => Some(pair),
            None => {
                error = Some(c"tcp address must be host:port");
                None
            }
        }
    } else {
        None
    };
    let mut success = false;
    // SAFETY: Caller passes valid `Loop`, live `Stream`, NUL-terminated `address`, and `req`.
    unsafe {
        legacy::set_request_data(req, status.as_ptr().cast());
        if let Some((ref buf, index)) = host_port
            && legacy::resolve_socket(
                legacy::raw_loop(loop_),
                buf.as_ptr(),
                buf[index + 1..].as_ptr(),
                true,
                &mut info,
            ) != 0
        {
            error = Some(c"failed to lookup host or port");
        }
        if !tcp || !info.is_null() {
            let mut ai = info;
            loop {
                let uv = st.uv_ptr();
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
                    legacy::connect_pipe(
                        req,
                        uv,
                        address.as_ptr().cast(),
                        legacy::socket_connect_complete,
                    );
                }
                stream::init_live(ptr::null_mut(), st, -1, uv);
                let is_closed = Cell::new(false);
                st.write_field(stream_host::INTERNAL_CLOSE_CB, Some(closed_native as Close));
                st.write_field(
                    stream_host::INTERNAL_DATA,
                    is_closed.as_ptr().cast::<c_void>(),
                );
                status.set(1);
                until(timeout as i64, || status.get() != 1);
                if status.get() == 0 {
                    success = true;
                    break;
                }
                stream::may_close_live(st);
                until(-1, || is_closed.get());
                if tcp {
                    ai = legacy::next_socket_address(ai);
                    if !ai.is_null() {
                        continue;
                    }
                }
                error = Some(c"connection refused");
                break;
            }
        }
        legacy::free_addresses(info);
    }
    st.write_field(stream_host::INTERNAL_CLOSE_CB, None::<Close>);
    st.write_field(stream_host::INTERNAL_DATA, ptr::null_mut::<c_void>());
    if success {
        Ok(())
    } else {
        Err(error.unwrap_or(c"connection refused"))
    }
}
fn alive_live(
    loop_: *mut c_void,
    addr: &CStr,
    st: stream::LiveStream<'_>,
    req: *mut c_void,
) -> bool {
    if connect_live(loop_, st, false, addr, 500, req).is_err() {
        return false;
    }
    let is_closed = Cell::new(false);
    st.write_field(stream_host::INTERNAL_CLOSE_CB, Some(closed_native as Close));
    st.write_field(
        stream_host::INTERNAL_DATA,
        is_closed.as_ptr().cast::<c_void>(),
    );
    stream::may_close_live(st);
    until(-1, || is_closed.get());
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

/// # Safety
/// Retains Neovim's C `socket_watcher_accept` entry point contract.
#[unsafe(export_name = "socket_watcher_accept")]
pub unsafe extern "C" fn entry_socket_watcher_accept(w: *mut c_void, s: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live initialized `SocketWatcher` and writable `Stream` storage.
    let (Some(sw), Some(st)) = (unsafe {
        (
            LiveSocketWatcher::from_raw(w),
            stream::LiveStream::from_raw(s),
        )
    }) else {
        return socket_host::INVALID;
    };
    accept_live(sw, st)
}
pub use entry_socket_watcher_accept as reovim_event_socket_socket_watcher_accept;

export!(op_void "socket_watcher_close", entry_socket_watcher_close, reovim_event_socket_socket_watcher_close, close_live, (cb: Option<Close>));

/// # Safety
/// Native layout/scratch and callback payloads remain live until completion and close.
pub unsafe extern "C" fn reovim_event_socket_alive(
    loop_: *mut c_void,
    addr: *const u8,
    s: *mut c_void,
    req: *mut c_void,
) -> bool {
    if addr.is_null() || s.is_null() {
        return false;
    }
    // SAFETY: Caller passes valid `Loop`, NUL-terminated `addr`, `READ_SIZE` scratch `s`, and `req`.
    let (addr, Some(st)) = (unsafe {
        ptr::write_bytes(s.cast::<u8>(), 0, socket_host::READ_SIZE);
        (CStr::from_ptr(addr.cast()), stream::LiveStream::from_raw(s))
    }) else {
        return false;
    };
    alive_live(loop_, addr, st, req)
}

export!(shim reovim_event_socket_connection_cb, handle_socket_connection, (handle: *mut c_void, status: i32) -> ());

/// # Safety
/// Caller passes valid `Loop`, `Stream`, NUL-terminated `address`, `error`, and `req`.
pub unsafe fn reovim_event_socket_connect(
    loop_: *mut c_void,
    s: *mut c_void,
    tcp: bool,
    address: *const u8,
    timeout: i32,
    error: *mut *const u8,
    req: *mut c_void,
) -> bool {
    if address.is_null() {
        return false;
    }
    // SAFETY: Caller passes valid `Stream`, NUL-terminated `address`, and optional writable `error`.
    let (Some(st), address, error_slot) = (unsafe {
        (
            stream::LiveStream::from_raw(s),
            CStr::from_ptr(address.cast()),
            error.as_mut(),
        )
    }) else {
        return false;
    };
    match connect_live(loop_, st, tcp, address, timeout, req) {
        Ok(()) => true,
        Err(msg) => {
            if let Some(slot) = error_slot {
                *slot = msg.as_ptr().cast();
            }
            false
        }
    }
}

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
