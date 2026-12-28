//! The byte streams of the editor: files that are read from the loop, pipes and sockets.
//!
//! The registry owns the libuv handle from here to its close callback, so an operation on a handle that was
//! closed is an error and not a use of freed storage. Without a step of the loop in between nothing here runs
//! a callback.

use super::{
    Entry, HandleKind, INVALID, MAIN, Request, close_handle_then, ffi, handle_id, handle_ptr,
    register_handle, stream::SocketStorage, with_active,
};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    legacy::{Buffer, run_trampoline},
    registry::HandleId,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::{net::SocketAddr, rc::Rc};

/// The first size of a read buffer, nvim's `ARENA_BLOCK_SIZE`.
const INITIAL_SIZE: usize = 4096;
/// The size of a buffer that filled up once, and what is read in one step at most.
pub const BLOCK_SIZE: usize = 65_536;

/// What was read and not yet consumed: `bytes[read..write]`. The rest of `bytes` is free space for libuv.
pub struct ReadBuffer {
    bytes: Vec<u8>,
    read: usize,
    write: usize,
}

impl Default for ReadBuffer {
    fn default() -> Self {
        Self {
            bytes: vec![0; INITIAL_SIZE],
            read: 0,
            write: 0,
        }
    }
}

impl ReadBuffer {
    pub fn unread(&self) -> &[u8] {
        &self.bytes[self.read..self.write]
    }

    pub fn space(&mut self) -> &mut [u8] {
        &mut self.bytes[self.write..]
    }

    /// `count` bytes of the free space were filled.
    pub fn filled(&mut self, count: usize) {
        self.write += count;
        assert!(self.write <= self.bytes.len());
    }

    pub fn consume(&mut self, count: usize) {
        assert!(count <= self.write - self.read);
        self.bytes.copy_within(self.read + count..self.write, 0);
        self.write -= self.read + count;
        self.read = 0;
    }

    /// A buffer that filled up grows once to `BLOCK_SIZE` (RS-114 bulk RPC reads).
    pub fn grow(&mut self) {
        if self.bytes.len() < BLOCK_SIZE {
            self.bytes.resize(BLOCK_SIZE, 0);
        }
    }

    /// Puts `later` behind what is unread.
    pub fn append(&mut self, later: &[u8]) {
        if self.bytes.len() - self.write < later.len() {
            self.bytes.resize(self.write + later.len(), 0);
        }
        self.space()[..later.len()].copy_from_slice(later);
        self.filled(later.len());
    }
}

/// What the loop tells the owner of a stream.
pub trait StreamEvents {
    /// Gives the buffer for the next read away, until `read` brings it back. None: nothing is read now.
    fn space(&self) -> Option<Box<ReadBuffer>>;
    /// A read ended with `count` bytes, which are in the buffer already, or with an error of libuv.
    fn read(&self, buffer: Option<Box<ReadBuffer>>, count: isize);
    /// The loop has nothing else to do: a file can be read.
    fn idle(&self);
}

/// The part of a registry entry that only a stream has.
pub(super) struct StreamPart {
    events: Rc<dyn StreamEvents>,
    /// The buffer that libuv reads into, between its two callbacks.
    lent: Option<Box<ReadBuffer>>,
}

/// An open handle of the main loop: an idle watcher that reads a file, a pipe or a TCP socket.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StreamHandle {
    id: HandleId,
    kind: HandleKind,
}

fn register(
    kind: HandleKind,
    init: impl FnOnce(*mut c_void, *mut c_void) -> i32,
) -> UvResult<StreamHandle> {
    register_handle(kind, init).map(|id| StreamHandle { id, kind })
}

/// The status of a call on a handle that is not open.
pub const INVALID_STATUS: i32 = INVALID.0;

impl StreamHandle {
    pub fn pipe() -> UvResult<Self> {
        register(HandleKind::Pipe, |loop_, pipe| {
            // SAFETY: register_handle provides a live loop and stable pipe storage.
            unsafe { ffi::uv_pipe_init(loop_, pipe, 0) }
        })
    }

    /// A handle for a file, which libuv cannot watch: it is read whenever the loop is idle.
    pub fn file() -> UvResult<Self> {
        register(HandleKind::Idle, |loop_, idle| {
            // SAFETY: register_handle provides a live loop and stable idle storage.
            unsafe { ffi::uv_idle_init(loop_, idle) }
        })
    }

    /// A console of Windows, where a pipe cannot take one.
    pub fn tty(fd: i32) -> UvResult<Self> {
        register(HandleKind::Tty, |loop_, tty| {
            // SAFETY: register_handle provides a live loop and stable TTY storage.
            unsafe { ffi::uv_tty_init(loop_, tty, fd, 0) }
        })
    }

    /// A socket without the delay of small writes.
    pub fn tcp() -> UvResult<Self> {
        register(HandleKind::Tcp, |loop_, tcp| {
            // SAFETY: register_handle provides a live loop and stable TCP storage.
            unsafe {
                let status = ffi::uv_tcp_init(loop_, tcp);
                ffi::uv_tcp_nodelay(tcp, 1);
                status
            }
        })
    }

    pub const fn is_file(self) -> bool {
        matches!(self.kind, HandleKind::Idle)
    }

    pub const fn is_tcp(self) -> bool {
        matches!(self.kind, HandleKind::Tcp)
    }

    pub const fn is_tty(self) -> bool {
        matches!(self.kind, HandleKind::Tty)
    }

    fn raw(self) -> UvResult<*mut c_void> {
        handle_ptr(self.id, self.kind)
    }

    /// The handle for a call of libuv that is not made here: the stdio of a new process on Windows.
    pub fn as_raw(self) -> *mut c_void {
        self.raw().unwrap_or(ptr::null_mut())
    }

    /// Who hears of the reads of this stream.
    pub fn set_events(self, events: Rc<dyn StreamEvents>) {
        let part = StreamPart { events, lent: None };
        drop(with_active(self.id, self.kind, |entry| {
            entry.stream.replace(part)
        }));
    }

    /// The pipe takes `fd` over when the status is 0.
    pub fn open(self, fd: i32) -> i32 {
        match self.raw() {
            // SAFETY: an active pipe of the registry.
            Ok(pipe) if self.kind == HandleKind::Pipe => unsafe { ffi::uv_pipe_open(pipe, fd) },
            _ => INVALID.0,
        }
    }

    pub fn start(self) {
        let Ok(raw) = self.raw() else { return };
        // SAFETY: an active handle of the kind that each call is for.
        unsafe {
            if self.is_file() {
                ffi::uv_idle_start(raw, file_idle);
            } else {
                ffi::uv_read_start(raw, read_buffer, read_complete);
            }
        }
    }

    pub fn stop(self) {
        let Ok(raw) = self.raw() else { return };
        // SAFETY: as in `start`.
        unsafe {
            if self.is_file() {
                ffi::uv_idle_stop(raw);
            } else {
                ffi::uv_read_stop(raw);
            }
        }
    }

    /// The bytes that wait to be written.
    pub fn queued(self) -> usize {
        match self.raw() {
            // SAFETY: an active pipe or socket.
            Ok(raw) if !self.is_file() => unsafe { ffi::uv_stream_get_write_queue_size(raw) },
            _ => 0,
        }
    }

    pub fn receive_buffer_size(self) -> Option<i32> {
        let raw = self.raw().ok().filter(|_| !self.is_file())?;
        let mut size = 0;
        // SAFETY: an active pipe or socket, and libuv writes the size before it returns.
        (unsafe { ffi::uv_recv_buffer_size(raw, &mut size) } == 0).then_some(size)
    }

    /// Writes what fits right now, and answers how many bytes that were or an error.
    pub fn try_write(self, bytes: &[u8]) -> i32 {
        match self.raw() {
            Ok(raw) if !self.is_file() => {
                let buf = Buffer::new(bytes.as_ptr().cast_mut().cast(), bytes.len());
                // SAFETY: an active pipe or socket; libuv only reads the bytes, before it returns.
                unsafe { ffi::uv_try_write(raw, (&raw const buf).cast(), 1) }
            }
            _ => INVALID.0,
        }
    }

    /// Queues `bytes[from..]`. The request has its own reference to the bytes, which goes before `done` runs
    /// with the status. When libuv refuses the request its error is the result, and `done` never runs.
    pub fn write(self, bytes: Rc<Vec<u8>>, from: usize, done: impl FnOnce(i32) + 'static) -> i32 {
        let Ok(raw) = self.raw() else {
            return INVALID.0;
        };
        if self.is_file() {
            return INVALID.0;
        }
        let rest = &bytes[from..];
        let buf = Buffer::new(rest.as_ptr().cast_mut().cast(), rest.len());
        let write = Write {
            bytes,
            done: Box::new(done),
        };
        submitted(Request::submit(UV_WRITE, write, |request| {
            // SAFETY: an active pipe or socket. The request owns the bytes until `written` takes it, and
            // libuv copies the buffer record.
            unsafe {
                ffi::uv_write(
                    request,
                    raw,
                    (&raw const buf).cast(),
                    1,
                    written as *const c_void,
                )
            }
        }))
    }

    /// Connects a socket. `done` runs from the loop with the status, also when the handle is closed before.
    pub fn connect_tcp(self, address: SocketAddr, done: impl FnOnce(i32) + 'static) -> i32 {
        let Ok(raw) = self.raw() else {
            return INVALID.0;
        };
        if self.kind != HandleKind::Tcp {
            return INVALID.0;
        }
        let address = SocketStorage::for_address(address);
        submitted(Request::submit(
            UV_CONNECT,
            Connect(Box::new(done)),
            // SAFETY: an active socket; libuv copies the address before it returns.
            |request| unsafe { ffi::uv_tcp_connect(request, raw, address.ptr(), connected) },
        ))
    }

    /// Connects a pipe, as `connect_tcp`. An error of the name comes to `done` too.
    pub fn connect_pipe(self, name: &CStr, done: impl FnOnce(i32) + 'static) -> i32 {
        let Ok(raw) = self.raw() else {
            return INVALID.0;
        };
        if self.kind != HandleKind::Pipe {
            return INVALID.0;
        }
        submitted(Request::submit(
            UV_CONNECT,
            Connect(Box::new(done)),
            |request| {
                // SAFETY: an active pipe; libuv copies the name before it returns.
                unsafe { ffi::uv_pipe_connect(request, raw, name.as_ptr().cast(), connected) };
                0
            },
        ))
    }

    /// Gives a socket its address. The status of libuv, which tells of an address in use only at `listen`.
    pub fn bind_tcp(self, address: SocketAddr) -> i32 {
        match self.raw() {
            Ok(socket) if self.is_tcp() => {
                let address = SocketStorage::for_address(address);
                // SAFETY: an active socket; libuv copies the address before it returns.
                unsafe { ffi::uv_tcp_bind(socket, address.ptr(), 0) }
            }
            _ => INVALID.0,
        }
    }

    /// Gives a pipe its name. One that is too long is refused and not cut.
    pub fn bind_pipe(self, name: &CStr) -> i32 {
        const NO_TRUNCATE: u32 = 1;
        match self.raw() {
            Ok(pipe) if self.kind == HandleKind::Pipe => {
                let bytes = name.to_bytes();
                // SAFETY: an active pipe; libuv copies the name before it returns.
                unsafe { ffi::uv_pipe_bind2(pipe, bytes.as_ptr(), bytes.len(), NO_TRUNCATE) }
            }
            _ => INVALID.0,
        }
    }

    /// Waits for clients of a pipe or socket that has its address. `clients` runs from the loop for each of
    /// them with the status, and takes it with `accept`.
    pub fn listen(self, backlog: i32, clients: impl Fn(i32) + 'static) -> i32 {
        let Ok(server) = self.raw() else {
            return INVALID.0;
        };
        if self.kind != HandleKind::Pipe && !self.is_tcp() {
            return INVALID.0;
        }
        let clients: Rc<dyn Fn(i32)> = Rc::new(clients);
        let previous = with_active(self.id, self.kind, |entry| entry.clients.replace(clients));
        drop(previous);
        // SAFETY: an active pipe or socket.
        unsafe { ffi::uv_listen(server, backlog, connection) }
    }

    /// The port that a socket has, which the system chose when its address had none.
    pub fn port(self) -> Option<u16> {
        let socket = self.raw().ok().filter(|_| self.is_tcp())?;
        SocketStorage::filled(|storage, len| {
            // SAFETY: an active socket; libuv writes at most `len` bytes before it returns.
            unsafe { ffi::uv_tcp_getsockname(socket, storage, len) }
        })
        .map(|address| address.port())
    }

    /// The next client of a listening server as a stream of its own.
    pub fn accept(self) -> UvResult<Self> {
        let server = with_active(self.id, self.kind, |entry| {
            entry.clients.as_ref().map(|_| entry.raw.ptr())
        })?
        .ok_or(INVALID)?;
        let client = if self.is_tcp() {
            Self::tcp()?
        } else {
            Self::pipe()?
        };
        // SAFETY: a server that `listen` was called for and a new handle of the same kind. Without a
        // client that waits the status is an error.
        let status = unsafe { ffi::uv_accept(server, client.raw()?) };
        if status != 0 {
            client.close(|| {});
            return Err(UvError(status));
        }
        Ok(client)
    }

    /// Closes the handle. `closed` runs from the loop when libuv has let go of it, after every request of the
    /// handle has ended. False: it was closing already, and `closed` does not run.
    pub fn close(self, closed: impl FnOnce() + 'static) -> bool {
        let open = self.raw().is_ok();
        close_handle_then(self.id, self.kind, Box::new(closed));
        open
    }
}

fn submitted(result: UvResult<()>) -> i32 {
    result.map_or_else(|error| error.0, |()| 0)
}

const UV_CONNECT: i32 = 2;
const UV_WRITE: i32 = 3;

/// A write that libuv has not finished: the bytes it reads from, and what runs when it is done with them.
struct Write {
    bytes: Rc<Vec<u8>>,
    done: Box<dyn FnOnce(i32)>,
}

struct Connect(Box<dyn FnOnce(i32)>);

unsafe extern "C" fn written(request: *mut c_void, status: i32) {
    run_trampoline(|| {
        // SAFETY: libuv completes each request that `write` submitted exactly once.
        let write = unsafe { Request::<Write>::take(request) }.data;
        drop(write.bytes);
        (write.done)(status);
    });
}

unsafe extern "C" fn connected(request: *mut c_void, status: i32) {
    run_trampoline(|| {
        // SAFETY: libuv completes each request that a connect submitted exactly once.
        let connect = unsafe { Request::<Connect>::take(request) }.data;
        (connect.0)(status);
    });
}

unsafe extern "C" fn connection(handle: *mut c_void, status: i32) {
    run_trampoline(|| {
        // SAFETY: libuv passes a handle of the registry that `listen` was called for.
        let id = unsafe { handle_id(handle) };
        let clients = MAIN.with_borrow_mut(|state| state.handles.get_mut(id?)?.clients.clone());
        if let Some(clients) = clients {
            clients(status);
        }
    });
}

/// Runs `call` on the stream part of a handle, also while that closes.
fn with_part<T>(id: Option<HandleId>, call: impl FnOnce(&mut StreamPart) -> T) -> Option<T> {
    MAIN.with_borrow_mut(|state| state.handles.get_mut(id?)?.stream.as_mut().map(call))
}

fn events(id: Option<HandleId>) -> Option<Rc<dyn StreamEvents>> {
    with_part(id, |part| part.events.clone())
}

/// Leaves `buffer` with the handle while libuv reads into its space.
fn lend(id: Option<HandleId>, buffer: Option<Box<ReadBuffer>>) -> Buffer {
    with_part(id, |part| {
        part.lent = buffer;
        part.lent.as_mut().map(|buffer| {
            let space = buffer.space();
            Buffer::new(space.as_mut_ptr().cast(), space.len())
        })
    })
    .flatten()
    .unwrap_or(Buffer::new(ptr::null_mut(), 0))
}

unsafe extern "C" fn read_buffer(handle: *mut c_void, _suggested: usize, buf: *mut c_void) {
    run_trampoline(|| {
        // SAFETY: libuv passes a handle of the registry that `start` was called for.
        let id = unsafe { handle_id(handle) };
        let space = lend(id, events(id).and_then(|events| events.space()));
        // SAFETY: libuv passes a buffer record of its own to fill in.
        unsafe { buf.cast::<Buffer>().write(space) };
    });
}

unsafe extern "C" fn read_complete(handle: *mut c_void, count: isize, _buf: *const c_void) {
    run_trampoline(|| {
        // SAFETY: as in `read_buffer`.
        let id = unsafe { handle_id(handle) };
        let mut buffer = with_part(id, |part| part.lent.take()).flatten();
        if let (Some(buffer), Ok(count)) = (&mut buffer, usize::try_from(count)) {
            buffer.filled(count);
        }
        if let Some(events) = events(id) {
            events.read(buffer, count);
        }
    });
}

unsafe extern "C" fn file_idle(handle: *mut c_void) {
    run_trampoline(|| {
        // SAFETY: as in `read_buffer`.
        let id = unsafe { handle_id(handle) };
        if let Some(events) = events(id) {
            events.idle();
        }
    });
}

impl Entry {
    /// The editor closes its streams itself, in the order of their owners.
    pub(super) fn is_stream(&self) -> bool {
        self.stream.is_some()
    }
}
