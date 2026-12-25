use super::{
    EventCallback, HandleKind, INVALID, ReadCallback, Request, active_kind, can_dispatch,
    close_handle, dispatch, fast_callback_boundary, ffi, handle_id, handle_ptr, is_closing_handle,
    register_handle, status, update_callback,
};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    registry::HandleId,
};
use core::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    mem::MaybeUninit,
};
use std::{
    ffi::CString,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6},
    ptr,
    rc::Rc,
    slice,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TcpId(pub(in crate::runtime_rs::uv) HandleId);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PipeId(pub(in crate::runtime_rs::uv) HandleId);

pub type StreamCompletion = Box<dyn FnOnce(UvResult<()>)>;
#[derive(Clone)]
pub struct StreamRequest(Rc<Cell<bool>>);

impl StreamRequest {
    pub fn is_pending(&self) -> bool {
        self.0.get()
    }

    pub fn same_request(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

struct PendingRequest(StreamRequest);

impl Drop for PendingRequest {
    fn drop(&mut self) {
        self.0.0.set(false);
    }
}

struct Completion {
    callback: Option<StreamCompletion>,
    pending: Option<PendingRequest>,
}

impl Completion {
    fn untracked(callback: Option<StreamCompletion>) -> Self {
        Self {
            callback,
            pending: None,
        }
    }

    fn finish(self, code: i32) {
        drop(self.pending);
        if let Some(callback) = self.callback.filter(|_| can_dispatch()) {
            callback(status(code));
        }
    }

    fn track(
        callback: Option<StreamCompletion>,
        submit: impl FnOnce(Self) -> UvResult<()>,
    ) -> UvResult<StreamRequest> {
        let request = StreamRequest(Rc::new(Cell::new(true)));
        submit(Self {
            callback,
            pending: Some(PendingRequest(request.clone())),
        })?;
        Ok(request)
    }
}

const UV_CONNECT: i32 = 2;
const UV_WRITE: i32 = 3;
const UV_SHUTDOWN: i32 = 4;
const UV_EOF: isize = -4095;
const UV_PIPE_NO_TRUNCATE: u32 = 1;

#[repr(C, align(16))]
struct SocketStorage([u8; 128]);

impl SocketStorage {
    fn for_address(address: SocketAddr) -> Self {
        let mut storage = Self([0; 128]);
        match address {
            SocketAddr::V4(addr) => {
                let bytes = &mut storage.0[..16];
                write_sockaddr_family(bytes, AF_INET);
                bytes[2..4].copy_from_slice(&addr.port().to_be_bytes());
                bytes[4..8].copy_from_slice(&addr.ip().octets());
            }
            SocketAddr::V6(addr) => {
                let bytes = &mut storage.0[..28];
                write_sockaddr_family(bytes, AF_INET6);
                bytes[2..4].copy_from_slice(&addr.port().to_be_bytes());
                bytes[4..8].copy_from_slice(&addr.flowinfo().to_be_bytes());
                bytes[8..24].copy_from_slice(&addr.ip().octets());
                bytes[24..28].copy_from_slice(&addr.scope_id().to_ne_bytes());
            }
        }
        storage
    }

    fn ptr(&self) -> *const c_void {
        self.0.as_ptr().cast()
    }
}

const AF_INET: u16 = 2;

fn write_sockaddr_family(buf: &mut [u8], family: u16) {
    if cfg!(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "aix"
    )) {
        buf[0] = buf.len() as u8;
        buf[1] = family as u8;
    } else {
        buf[0..2].copy_from_slice(&family.to_ne_bytes());
    }
}

#[cfg(target_vendor = "apple")]
const AF_INET6: u16 = 30;
#[cfg(any(target_os = "freebsd", target_os = "dragonfly"))]
const AF_INET6: u16 = 28;
#[cfg(any(target_os = "netbsd", target_os = "openbsd", target_os = "aix"))]
const AF_INET6: u16 = 24;
#[cfg(target_os = "windows")]
const AF_INET6: u16 = 23;
#[cfg(any(target_os = "solaris", target_os = "illumos"))]
const AF_INET6: u16 = 26;
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "freebsd",
    target_os = "dragonfly",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "aix",
    target_os = "windows",
    target_os = "solaris",
    target_os = "illumos"
)))]
const AF_INET6: u16 = 10;

pub(in crate::runtime_rs::uv) fn decode_sockaddr_bytes(bytes: &[u8]) -> Option<SocketAddr> {
    if bytes.len() < 2 {
        return None;
    }
    let family = if cfg!(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "aix"
    )) {
        u16::from(bytes[1])
    } else {
        u16::from_ne_bytes([bytes[0], bytes[1]])
    };
    match family {
        AF_INET if bytes.len() >= 8 => Some(SocketAddr::V4(SocketAddrV4::new(
            Ipv4Addr::new(bytes[4], bytes[5], bytes[6], bytes[7]),
            u16::from_be_bytes([bytes[2], bytes[3]]),
        ))),
        AF_INET6 if bytes.len() >= 28 => Some(SocketAddr::V6(SocketAddrV6::new(
            Ipv6Addr::from(<[u8; 16]>::try_from(&bytes[8..24]).ok()?),
            u16::from_be_bytes([bytes[2], bytes[3]]),
            u32::from_be_bytes(bytes[4..8].try_into().ok()?),
            u32::from_ne_bytes(bytes[24..28].try_into().ok()?),
        ))),
        _ => None,
    }
}

#[repr(C)]
struct Buffer {
    #[cfg(windows)]
    len: u32,
    base: *mut u8,
    #[cfg(unix)]
    len: usize,
}

impl Buffer {
    fn new(base: *mut u8, len: usize) -> Self {
        Self {
            base,
            #[cfg(windows)]
            len: len as u32,
            #[cfg(unix)]
            len,
        }
    }

    fn len(&self) -> usize {
        #[cfg(windows)]
        let len = self.len as usize;
        #[cfg(unix)]
        let len = self.len;
        len
    }
}

pub fn tcp_new() -> UvResult<TcpId> {
    register_handle(HandleKind::Tcp, |loop_, tcp| {
        // SAFETY: register_handle provides a live loop and stable TCP storage.
        unsafe { ffi::uv_tcp_init(loop_, tcp) }
    })
    .map(TcpId)
}

pub fn tcp_new_with_flags(flags: u32) -> UvResult<TcpId> {
    register_handle(HandleKind::Tcp, |loop_, tcp| {
        // SAFETY: register_handle supplies stable storage on the live main loop.
        unsafe { ffi::uv_tcp_init_ex(loop_, tcp, flags) }
    })
    .map(TcpId)
}

pub fn tcp_family_flag(name: &str) -> Option<u32> {
    Some(match name {
        "unix" => 1,
        "inet" => 2,
        "inet6" => u32::from(AF_INET6),
        #[cfg(any(target_os = "linux", target_os = "android"))]
        "as25" => 3,
        #[cfg(any(target_os = "linux", target_os = "android"))]
        "ipx" => 4,
        #[cfg(target_os = "windows")]
        "ipx" => 6,
        #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "android")))]
        "ipx" => 23,
        #[cfg(any(target_os = "linux", target_os = "android"))]
        "appletalk" => 5,
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        "appletalk" => 16,
        #[cfg(any(target_os = "linux", target_os = "android"))]
        "atmpvc" => 8,
        #[cfg(any(target_os = "linux", target_os = "android"))]
        "x25" => 9,
        #[cfg(any(target_os = "linux", target_os = "android"))]
        "netlink" => 16,
        #[cfg(any(target_os = "linux", target_os = "android"))]
        "packet" => 17,
        _ => return None,
    })
}

pub fn parse_tcp_address(host: &CStr, port: i32) -> UvResult<SocketAddr> {
    let mut storage = SocketStorage([0; 128]);
    let address = storage.0.as_mut_ptr().cast();
    // SAFETY: the host is a C string and the buffer is valid for either sockaddr type.
    let len = unsafe {
        if ffi::uv_ip4_addr(host.as_ptr(), port, address) == 0 {
            16
        } else {
            status(ffi::uv_ip6_addr(host.as_ptr(), port, address))?;
            28
        }
    };
    decode_sockaddr_bytes(&storage.0[..len]).ok_or(INVALID)
}

pub fn tcp_bind(id: TcpId, address: SocketAddr) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    let address = SocketStorage::for_address(address);
    // SAFETY: the registry keeps handle live, and address lives through bind.
    status(unsafe { ffi::uv_tcp_bind(handle, address.ptr(), 0) })
}

fn tcp_name(
    id: TcpId,
    get_name: impl FnOnce(*mut c_void, *mut c_void, *mut i32) -> i32,
) -> UvResult<SocketAddr> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    let mut address = SocketStorage([0; 128]);
    let mut len = address.0.len() as i32;
    status(get_name(handle, address.0.as_mut_ptr().cast(), &mut len))?;
    usize::try_from(len)
        .ok()
        .and_then(|len| address.0.get(..len))
        .and_then(decode_sockaddr_bytes)
        .ok_or(INVALID)
}

pub fn tcp_getsockname(id: TcpId) -> UvResult<SocketAddr> {
    tcp_name(id, |handle, address, len| {
        // SAFETY: tcp_name validates the handle and supplies a sockaddr_storage output.
        unsafe { ffi::uv_tcp_getsockname(handle, address, len) }
    })
}

pub fn tcp_getpeername(id: TcpId) -> UvResult<SocketAddr> {
    tcp_name(id, |handle, address, len| {
        // SAFETY: tcp_name validates the handle and supplies a sockaddr_storage output.
        unsafe { ffi::uv_tcp_getpeername(handle, address, len) }
    })
}

fn stream_get_write_queue_size(id: HandleId, kind: HandleKind) -> UvResult<usize> {
    let handle = handle_ptr(id, kind)?;
    // SAFETY: the registry validated a live `uv_stream_t` on the main loop.
    Ok(unsafe { ffi::uv_stream_get_write_queue_size(handle) })
}

pub fn tcp_get_write_queue_size(id: TcpId) -> UvResult<usize> {
    stream_get_write_queue_size(id.0, HandleKind::Tcp)
}

unsafe extern "C" fn connection_ready(handle: *mut c_void, code: i32) {
    fast_callback_boundary(|| {
        // SAFETY: libuv passes the initialized listener with its ID in the data field.
        let Some(id) = (unsafe { handle_id(handle) }) else {
            return;
        };
        if let Some(kind @ (HandleKind::Tcp | HandleKind::Pipe)) = active_kind(id) {
            dispatch(
                id,
                kind,
                |entry| &mut entry.event,
                |event| {
                    if let EventCallback::Connection(callback) = event {
                        callback(status(code));
                    }
                },
            );
        }
    });
}

fn listen(
    id: HandleId,
    kind: HandleKind,
    backlog: i32,
    callback: impl FnMut(UvResult<()>) + 'static,
) -> UvResult<()> {
    let handle = handle_ptr(id, kind)?;
    // SAFETY: the registry owns the active stream and libuv defers connection_ready.
    status(unsafe { ffi::uv_listen(handle, backlog, connection_ready) })?;
    update_callback(
        id,
        kind,
        |entry| &mut entry.event,
        Some(EventCallback::Connection(Box::new(callback))),
    )
}

pub fn tcp_listen(
    id: TcpId,
    backlog: i32,
    callback: impl FnMut(UvResult<()>) + 'static,
) -> UvResult<()> {
    listen(id.0, HandleKind::Tcp, backlog, callback)
}

pub fn pipe_listen(
    id: PipeId,
    backlog: i32,
    callback: impl FnMut(UvResult<()>) + 'static,
) -> UvResult<()> {
    listen(id.0, HandleKind::Pipe, backlog, callback)
}

fn accept(
    server: HandleId,
    server_kind: HandleKind,
    client: HandleId,
    client_kind: HandleKind,
) -> UvResult<()> {
    let server = handle_ptr(server, server_kind)?;
    let client = handle_ptr(client, client_kind)?;
    if server == client {
        return Err(INVALID);
    }
    // SAFETY: both handles are distinct streams owned by the same main-loop registry.
    status(unsafe { ffi::uv_accept(server, client) })
}

pub fn tcp_accept(server: TcpId, client: TcpId) -> UvResult<()> {
    accept(server.0, HandleKind::Tcp, client.0, HandleKind::Tcp)
}

pub fn pipe_accept(server: PipeId, client: PipeId) -> UvResult<()> {
    accept(server.0, HandleKind::Pipe, client.0, HandleKind::Pipe)
}

pub fn pipe_accept_tcp(server: PipeId, client: TcpId) -> UvResult<()> {
    accept(server.0, HandleKind::Pipe, client.0, HandleKind::Tcp)
}

unsafe extern "C" fn completed(request: *mut c_void, code: i32) {
    fast_callback_boundary(|| {
        // SAFETY: libuv completes each successfully submitted request exactly once.
        let request = unsafe { Request::<Completion>::take(request) };
        request.data.finish(code);
    });
}

fn connect(id: TcpId, address: SocketAddr, completion: Completion) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    let address = SocketStorage::for_address(address);
    Request::submit(UV_CONNECT, completion, |request| {
        // SAFETY: this live TCP handle belongs to the main loop; libuv consumes address here.
        unsafe { ffi::uv_tcp_connect(request, handle, address.ptr(), completed) }
    })
}

pub fn tcp_connect(
    id: TcpId,
    address: SocketAddr,
    callback: impl FnOnce(UvResult<()>) + 'static,
) -> UvResult<()> {
    connect(id, address, Completion::untracked(Some(Box::new(callback))))
}

pub fn tcp_connect_tracked(
    id: TcpId,
    address: SocketAddr,
    callback: StreamCompletion,
) -> UvResult<StreamRequest> {
    Completion::track(Some(callback), |completion| {
        connect(id, address, completion)
    })
}

pub fn pipe_new() -> UvResult<PipeId> {
    pipe_new_with_ipc(false)
}

pub fn pipe_new_with_ipc(ipc: bool) -> UvResult<PipeId> {
    register_handle(HandleKind::Pipe, |loop_, pipe| {
        // SAFETY: register_handle provides a live loop and stable pipe storage.
        unsafe { ffi::uv_pipe_init(loop_, pipe, i32::from(ipc)) }
    })
    .map(PipeId)
}

pub fn pipe_open(id: PipeId, fd: i32) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    // SAFETY: the registry keeps handle live. Libuv validates and takes the descriptor on success.
    status(unsafe { ffi::uv_pipe_open(handle, fd) })
}

pub fn pipe_bind(id: PipeId, name: &CStr) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    // SAFETY: the registry retains the live pipe, and bind borrows the name for this call.
    status(unsafe { ffi::uv_pipe_bind2(handle, name.as_ptr().cast(), name.to_bytes().len(), 0) })
}

fn connect_pipe(id: PipeId, name: &CStr, flags: u32, completion: Completion) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    Request::submit(UV_CONNECT, completion, |request| {
        // SAFETY: the active pipe and connect storage outlive submission; libuv copies name.
        unsafe {
            ffi::uv_pipe_connect2(
                request,
                handle,
                name.as_ptr(),
                name.to_bytes().len(),
                flags,
                completed,
            )
        }
    })
}

pub fn pipe_connect(
    id: PipeId,
    name: &CStr,
    callback: impl FnOnce(UvResult<()>) + 'static,
) -> UvResult<()> {
    connect_pipe(
        id,
        name,
        UV_PIPE_NO_TRUNCATE,
        Completion::untracked(Some(Box::new(callback))),
    )
}

pub fn pipe_connect_tracked(
    id: PipeId,
    name: &CStr,
    callback: Option<StreamCompletion>,
) -> UvResult<StreamRequest> {
    Completion::track(callback, |completion| connect_pipe(id, name, 0, completion))
}

unsafe extern "C" fn allocate(_handle: *mut c_void, suggested: usize, output: *mut c_void) {
    fast_callback_boundary(|| {
        // Returning a smaller buffer than suggested is allowed by libuv.
        let len = suggested.clamp(1, 64 * 1024);
        let allocation = Box::<[u8]>::new_uninit_slice(len);
        let base = Box::into_raw(allocation).cast::<u8>();
        // SAFETY: libuv provides writable uv_buf_t storage. read_result reclaims the allocation.
        unsafe { output.cast::<Buffer>().write(Buffer::new(base, len)) };
    });
}

unsafe extern "C" fn read_result(handle: *mut c_void, read: isize, input: *const c_void) {
    fast_callback_boundary(|| {
        let bytes = (!input.is_null())
            .then(|| {
                // SAFETY: libuv passes the uv_buf_t for this read, previously set by allocate.
                let input = unsafe { &*input.cast::<Buffer>() };
                (!input.base.is_null()).then(|| {
                    let block = ptr::slice_from_raw_parts_mut(
                        input.base.cast::<MaybeUninit<u8>>(),
                        input.len(),
                    );
                    // SAFETY: allocate made exactly this boxed slice and each read reclaims it once.
                    unsafe { Box::from_raw(block) }
                })
            })
            .flatten();
        if read == 0 {
            return;
        }
        // SAFETY: libuv passes one of our initialized stream handles.
        let Some(id) = (unsafe { handle_id(handle) }) else {
            return;
        };
        let result = if read == UV_EOF {
            Ok(None)
        } else if read < 0 {
            Err(UvError(read as i32))
        } else if let Some(bytes) = &bytes {
            let len = read as usize;
            if len > bytes.len() {
                return;
            }
            // SAFETY: libuv initialized the first read bytes and the allocation lives below.
            Ok(Some(unsafe {
                slice::from_raw_parts(bytes.as_ptr().cast::<u8>(), len)
            }))
        } else {
            return;
        };
        if let Some(kind @ (HandleKind::Tcp | HandleKind::Pipe)) = active_kind(id) {
            dispatch(
                id,
                kind,
                |entry| &mut entry.reader,
                |callback| callback(result),
            );
        }
    });
}

fn read_start(
    id: HandleId,
    kind: HandleKind,
    callback: impl FnMut(UvResult<Option<&[u8]>>) + 'static,
) -> UvResult<()> {
    let handle = handle_ptr(id, kind)?;
    // SAFETY: the registry owns this active stream and its read callbacks use our buffer allocator.
    status(unsafe { ffi::uv_read_start(handle, allocate, read_result) })?;
    update_callback(
        id,
        kind,
        |entry| &mut entry.reader,
        Some(Box::new(callback) as ReadCallback),
    )
}

fn read_stop(id: HandleId, kind: HandleKind) -> UvResult<()> {
    let handle = handle_ptr(id, kind)?;
    // SAFETY: the registry owns the active stream.
    status(unsafe { ffi::uv_read_stop(handle) })?;
    update_callback(id, kind, |entry| &mut entry.reader, None)
}

struct WriteRequest {
    _bytes: Vec<u8>,
    completion: Completion,
}

unsafe extern "C" fn written(request: *mut c_void, code: i32) {
    fast_callback_boundary(|| {
        // SAFETY: libuv completed this write; the box owns its buffer and completion.
        let request = unsafe { Request::<WriteRequest>::take(request) };
        request.data.completion.finish(code);
    });
}

fn write(id: HandleId, kind: HandleKind, bytes: &[u8], completion: Completion) -> UvResult<()> {
    let handle = handle_ptr(id, kind)?;
    if bytes.len() > u32::MAX as usize {
        return Err(INVALID);
    }
    let mut bytes = bytes.to_vec();
    let buffer = Buffer::new(bytes.as_mut_ptr(), bytes.len());
    Request::submit(
        UV_WRITE,
        WriteRequest {
            _bytes: bytes,
            completion,
        },
        |request| {
            // SAFETY: libuv copies the descriptor before returning, and the request owns its bytes.
            unsafe {
                ffi::uv_write(
                    request,
                    handle,
                    (&raw const buffer).cast(),
                    1,
                    written as *const c_void,
                )
            }
        },
    )
}

fn shutdown(id: HandleId, kind: HandleKind, completion: Completion) -> UvResult<()> {
    let handle = handle_ptr(id, kind)?;
    Request::submit(UV_SHUTDOWN, completion, |request| {
        // SAFETY: libuv owns the shutdown request until completed; handle belongs to the registry.
        unsafe { ffi::uv_shutdown(request, handle, completed) }
    })
}

pub fn tcp_read_start(
    id: TcpId,
    callback: impl FnMut(UvResult<Option<&[u8]>>) + 'static,
) -> UvResult<()> {
    read_start(id.0, HandleKind::Tcp, callback)
}

pub fn pipe_read_start(
    id: PipeId,
    callback: impl FnMut(UvResult<Option<&[u8]>>) + 'static,
) -> UvResult<()> {
    read_start(id.0, HandleKind::Pipe, callback)
}

pub fn tcp_read_stop(id: TcpId) -> UvResult<()> {
    read_stop(id.0, HandleKind::Tcp)
}

pub fn pipe_read_stop(id: PipeId) -> UvResult<()> {
    read_stop(id.0, HandleKind::Pipe)
}

pub fn tcp_write(id: TcpId, bytes: &[u8], callback: Option<StreamCompletion>) -> UvResult<()> {
    write(
        id.0,
        HandleKind::Tcp,
        bytes,
        Completion::untracked(callback),
    )
}

pub fn tcp_write_tracked(
    id: TcpId,
    bytes: &[u8],
    callback: Option<StreamCompletion>,
) -> UvResult<StreamRequest> {
    Completion::track(callback, |completion| {
        write(id.0, HandleKind::Tcp, bytes, completion)
    })
}

pub fn pipe_write_tracked(
    id: PipeId,
    bytes: &[u8],
    callback: Option<StreamCompletion>,
) -> UvResult<StreamRequest> {
    Completion::track(callback, |completion| {
        write(id.0, HandleKind::Pipe, bytes, completion)
    })
}

pub fn pipe_write(id: PipeId, bytes: &[u8], callback: Option<StreamCompletion>) -> UvResult<()> {
    write(
        id.0,
        HandleKind::Pipe,
        bytes,
        Completion::untracked(callback),
    )
}

pub fn tcp_shutdown(id: TcpId, callback: impl FnOnce(UvResult<()>) + 'static) -> UvResult<()> {
    shutdown(
        id.0,
        HandleKind::Tcp,
        Completion::untracked(Some(Box::new(callback))),
    )
}

pub fn tcp_shutdown_tracked(
    id: TcpId,
    callback: Option<StreamCompletion>,
) -> UvResult<StreamRequest> {
    Completion::track(callback, |completion| {
        shutdown(id.0, HandleKind::Tcp, completion)
    })
}

pub fn pipe_shutdown_tracked(
    id: PipeId,
    callback: Option<StreamCompletion>,
) -> UvResult<StreamRequest> {
    Completion::track(callback, |completion| {
        shutdown(id.0, HandleKind::Pipe, completion)
    })
}

pub fn pipe_shutdown(id: PipeId, callback: impl FnOnce(UvResult<()>) + 'static) -> UvResult<()> {
    shutdown(
        id.0,
        HandleKind::Pipe,
        Completion::untracked(Some(Box::new(callback))),
    )
}

pub fn tcp_is_closing(id: TcpId) -> bool {
    is_closing_handle(id.0, HandleKind::Tcp)
}

pub fn pipe_is_closing(id: PipeId) -> bool {
    is_closing_handle(id.0, HandleKind::Pipe)
}

pub fn tcp_close(id: TcpId) {
    close_handle(id.0, HandleKind::Tcp);
}

pub fn pipe_close(id: PipeId) {
    close_handle(id.0, HandleKind::Pipe);
}

pub fn tcp_open(id: TcpId, sock: i32) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    // SAFETY: `handle` is a live `uv_tcp_t` owned by the registry.
    status(unsafe { ffi::uv_tcp_open(handle, sock) })
}

pub fn tcp_nodelay(id: TcpId, enable: bool) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    // SAFETY: `handle` is a live `uv_tcp_t` owned by the registry.
    status(unsafe { ffi::uv_tcp_nodelay(handle, i32::from(enable)) })
}

pub fn tcp_keepalive(id: TcpId, enable: bool, delay: u32) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    // SAFETY: `handle` is a live `uv_tcp_t` owned by the registry.
    status(unsafe { ffi::uv_tcp_keepalive(handle, i32::from(enable), delay) })
}

pub fn tcp_simultaneous_accepts(id: TcpId, enable: bool) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    // SAFETY: `handle` is a live `uv_tcp_t` owned by the registry.
    status(unsafe { ffi::uv_tcp_simultaneous_accepts(handle, i32::from(enable)) })
}

pub fn tcp_close_reset(id: TcpId) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Tcp)?;
    // SAFETY: `handle` is a live `uv_tcp_t` owned by the registry; passing None avoids
    // double-freeing since the registry's `close_handle` frees storage on normal drop.
    let rc = unsafe { ffi::uv_tcp_close_reset(handle, None) };
    status(rc)
}

fn stream_set_blocking(id: HandleId, kind: HandleKind, blocking: bool) -> UvResult<()> {
    let handle = handle_ptr(id, kind)?;
    // SAFETY: `handle` is a live `uv_stream_t` owned by the registry.
    status(unsafe { ffi::uv_stream_set_blocking(handle, i32::from(blocking)) })
}

pub fn tcp_set_blocking(id: TcpId, blocking: bool) -> UvResult<()> {
    stream_set_blocking(id.0, HandleKind::Tcp, blocking)
}

pub fn pipe_set_blocking(id: PipeId, blocking: bool) -> UvResult<()> {
    stream_set_blocking(id.0, HandleKind::Pipe, blocking)
}

pub fn pipe_get_write_queue_size(id: PipeId) -> UvResult<usize> {
    stream_get_write_queue_size(id.0, HandleKind::Pipe)
}

pub fn pipe_bind2(id: PipeId, name: &[u8], flags: u32) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    // SAFETY: `handle` is a live `uv_pipe_t` and `name` is a readable byte slice.
    status(unsafe { ffi::uv_pipe_bind2(handle, name.as_ptr().cast(), name.len(), flags) })
}

pub fn pipe_chmod(id: PipeId, flags: i32) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    // SAFETY: `handle` is a live `uv_pipe_t` owned by the registry.
    status(unsafe { ffi::uv_pipe_chmod(handle, flags) })
}

pub fn pipe_connect2(
    id: PipeId,
    name: &[u8],
    flags: u32,
    callback: Option<StreamCompletion>,
) -> UvResult<StreamRequest> {
    let cname = CString::new(name).map_err(|_| UvError(-22))?;
    Completion::track(callback, |completion| {
        connect_pipe(id, &cname, flags, completion)
    })
}

pub fn pipe_getsockname(id: PipeId) -> UvResult<Vec<u8>> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    let mut buf = [0u8; 2048];
    let mut len = buf.len();
    // SAFETY: `handle` is a live `uv_pipe_t` and `buf` holds `len` writable bytes.
    status(unsafe { ffi::uv_pipe_getsockname(handle, buf.as_mut_ptr().cast(), &mut len) })?;
    Ok(buf[..len].to_vec())
}

pub fn pipe_getpeername(id: PipeId) -> UvResult<Vec<u8>> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    let mut buf = [0u8; 2048];
    let mut len = buf.len();
    // SAFETY: `handle` is a live `uv_pipe_t` and `buf` holds `len` writable bytes.
    status(unsafe { ffi::uv_pipe_getpeername(handle, buf.as_mut_ptr().cast(), &mut len) })?;
    Ok(buf[..len].to_vec())
}

pub fn pipe_pending_count(id: PipeId) -> UvResult<i32> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    // SAFETY: `handle` is a live `uv_pipe_t` owned by the registry.
    Ok(unsafe { ffi::uv_pipe_pending_count(handle) })
}

pub fn pipe_pending_instances(id: PipeId, count: i32) -> UvResult<()> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    // SAFETY: `handle` is a live `uv_pipe_t` owned by the registry.
    unsafe { ffi::uv_pipe_pending_instances(handle, count) };
    Ok(())
}

pub fn pipe_pending_type(id: PipeId) -> UvResult<Option<&'static str>> {
    let handle = handle_ptr(id.0, HandleKind::Pipe)?;
    // SAFETY: `handle` is a live `uv_pipe_t` owned by the registry.
    let kind = unsafe { ffi::uv_pipe_pending_type(handle) };
    Ok(match kind {
        7 => Some("pipe"),
        12 => Some("tcp"),
        15 => Some("udp"),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_sockaddr_bytes_ipv4() {
        let mut buf = [0u8; 16];
        write_sockaddr_family(&mut buf, AF_INET);
        buf[2..4].copy_from_slice(&8080u16.to_be_bytes());
        buf[4..8].copy_from_slice(&[127, 0, 0, 1]);
        assert_eq!(
            decode_sockaddr_bytes(&buf),
            Some(SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::new(127, 0, 0, 1),
                8080,
            )))
        );
    }

    #[test]
    fn decode_sockaddr_bytes_ipv6() {
        let mut buf = [0u8; 28];
        write_sockaddr_family(&mut buf, AF_INET6);
        buf[2..4].copy_from_slice(&443u16.to_be_bytes());
        buf[4..8].copy_from_slice(&0x1234u32.to_be_bytes());
        buf[23] = 1; // ::1
        buf[24..28].copy_from_slice(&7u32.to_ne_bytes());
        assert_eq!(
            decode_sockaddr_bytes(&buf),
            Some(SocketAddr::V6(SocketAddrV6::new(
                Ipv6Addr::LOCALHOST,
                443,
                0x1234,
                7,
            )))
        );
    }

    #[test]
    fn for_address_roundtrips_ipv4_and_ipv6() {
        let v4 = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 10), 9001));
        assert_eq!(
            decode_sockaddr_bytes(&SocketStorage::for_address(v4).0[..16]),
            Some(v4)
        );
        let v6 = SocketAddr::V6(SocketAddrV6::new(
            Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 1),
            8443,
            0x0001_2345,
            9,
        ));
        assert_eq!(
            decode_sockaddr_bytes(&SocketStorage::for_address(v6).0[..28]),
            Some(v6)
        );
    }

    #[test]
    fn decode_sockaddr_bytes_rejects_short_or_unknown() {
        assert_eq!(decode_sockaddr_bytes(&[]), None);
        assert_eq!(decode_sockaddr_bytes(&[0]), None);
        let mut short_v4 = [0u8; 7];
        write_sockaddr_family(&mut short_v4, AF_INET);
        assert_eq!(decode_sockaddr_bytes(&short_v4), None);
        let mut short_v6 = [0u8; 27];
        write_sockaddr_family(&mut short_v6, AF_INET6);
        assert_eq!(decode_sockaddr_bytes(&short_v6), None);
        let mut unknown = [0u8; 16];
        write_sockaddr_family(&mut unknown, 99);
        assert_eq!(decode_sockaddr_bytes(&unknown), None);
    }
}
