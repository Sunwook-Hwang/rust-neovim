//! The byte streams of the editor: files that are read from the loop, pipes and sockets.
//!
//! The registry owns the libuv handle from here to its close callback, so an operation on a handle that was
//! closed is an error and not a use of freed storage. Without a step of the loop in between nothing here runs
//! a callback.

use super::{
    Entry, HandleKind, HandleMeta, INVALID, MAIN, Request, close_handle_then,
    ffi::{self, DoneReq, Fresh, Idle, Loop, Native, Pipe, Stream, Tcp, Tty},
    handle_id, handle_ptr, register_handle,
    stream::SocketStorage,
    with_active, with_active_accept, with_active_native, with_active_open, with_active_stream,
};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    legacy::run_trampoline,
    luv_stream::Buffer,
    registry::HandleId,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::cstr_arg::CStrArg;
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

fn register<K: HandleMeta>(
    init: impl FnOnce(Loop<'_>, Fresh<'_, K>) -> i32,
) -> UvResult<StreamHandle> {
    register_handle::<K>(init).map(|id| StreamHandle { id, kind: K::KIND })
}

/// The status of a call on a handle that is not open.
pub const INVALID_STATUS: i32 = INVALID.0;

impl StreamHandle {
    pub fn pipe() -> UvResult<Self> {
        register::<Pipe>(|loop_, pipe| ffi::uv_pipe_init_typed(loop_, pipe, 0))
    }

    /// A handle for a file, which libuv cannot watch: it is read whenever the loop is idle.
    pub fn file() -> UvResult<Self> {
        register::<Idle>(|loop_, idle| ffi::uv_idle_init(loop_, idle))
    }

    /// A console of Windows, where a pipe cannot take one.
    pub fn tty(fd: i32) -> UvResult<Self> {
        register::<Tty>(|loop_, tty| ffi::uv_tty_init_typed(loop_, tty, fd, 0))
    }

    /// A socket without the delay of small writes.
    pub fn tcp() -> UvResult<Self> {
        let handle = register::<Tcp>(|loop_, tcp| ffi::uv_tcp_init(loop_, tcp))?;
        let _ = with_active_native::<Tcp, _>(handle.id, |tcp| ffi::uv_tcp_nodelay(tcp, 1));
        Ok(handle)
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
        with_active_open::<Pipe, _>(self.id, |pipe| ffi::uv_pipe_open_typed(pipe, fd))
            .unwrap_or(INVALID.0)
    }

    pub fn start(self) {
        if self.is_file() {
            let _ =
                with_active_open::<Idle, _>(self.id, |idle| ffi::uv_idle_start(idle, file_idle));
        } else {
            let _ = with_active_stream(self.id, self.kind, |stream| {
                ffi::uv_read_start(stream, read_buffer, read_complete)
            });
        }
    }

    pub fn stop(self) {
        if self.is_file() {
            let _ = with_active_native::<Idle, _>(self.id, |idle| ffi::uv_idle_stop(idle));
        } else {
            let _ = with_active_stream(self.id, self.kind, |stream| ffi::uv_read_stop(stream));
        }
    }

    /// The bytes that wait to be written.
    pub fn queued(self) -> usize {
        with_active_stream(self.id, self.kind, |stream| {
            ffi::uv_stream_get_write_queue_size(stream)
        })
        .unwrap_or(0)
    }

    pub fn receive_buffer_size(self) -> Option<i32> {
        let mut size = 0;
        let status = with_active_stream(self.id, self.kind, |stream| {
            ffi::uv_recv_buffer_size(stream.any(), &mut size)
        })
        .ok()?;
        (status == 0).then_some(size)
    }

    /// Writes what fits right now, and answers how many bytes that were or an error.
    pub fn try_write(self, bytes: &[u8]) -> i32 {
        let buf = Buffer::new(bytes.as_ptr().cast_mut(), bytes.len());
        with_active_stream(self.id, self.kind, |stream| {
            // SAFETY: an active pipe or socket; libuv only reads the bytes, before it returns.
            unsafe { ffi::uv_try_write(stream, &raw const buf, 1) }
        })
        .unwrap_or(INVALID.0)
    }

    /// Queues `bytes[from..]`. The request has its own reference to the bytes, which goes before `done` runs
    /// with the status. When libuv refuses the request its error is the result, and `done` never runs.
    pub fn write(self, bytes: Rc<Vec<u8>>, from: usize, done: impl FnOnce(i32) + 'static) -> i32 {
        if self.is_file() {
            return INVALID.0;
        }
        let rest = &bytes[from..];
        let buf = Buffer::new(rest.as_ptr().cast_mut(), rest.len());
        let write = Write {
            bytes,
            done: Box::new(done),
        };
        submitted(with_active_stream(self.id, self.kind, |stream| {
            Request::submit(UV_WRITE, write, |request| {
                // SAFETY: an active pipe or socket. The request owns the bytes until `written`
                // takes it, and libuv copies the buffer record synchronously.
                unsafe { ffi::uv_write_typed(request, stream, &raw const buf, 1, Some(written)) }
            })
        }))
    }

    /// Connects a socket. `done` runs from the loop with the status, also when the handle is closed before.
    pub fn connect_tcp(self, address: SocketAddr, done: impl FnOnce(i32) + 'static) -> i32 {
        if self.kind != HandleKind::Tcp {
            return INVALID.0;
        }
        let address = SocketStorage::for_address(address);
        submitted(with_active_open::<Tcp, _>(self.id, |socket| {
            Request::submit(UV_CONNECT, Connect(Box::new(done)), |request| {
                ffi::uv_tcp_connect(request, socket, &address, connected)
            })
        }))
    }

    /// Connects a pipe, as `connect_tcp`. An error of the name comes to `done` too.
    pub fn connect_pipe(self, name: &CStr, done: impl FnOnce(i32) + 'static) -> i32 {
        if self.kind != HandleKind::Pipe {
            return INVALID.0;
        }
        let name = CStrArg::new(name);
        submitted(with_active_open::<Pipe, _>(self.id, |pipe| {
            Request::submit(UV_CONNECT, Connect(Box::new(done)), |request| {
                ffi::uv_pipe_connect(request, pipe, name, connected);
                0
            })
        }))
    }

    /// Gives a socket its address. The status of libuv, which tells of an address in use only at `listen`.
    pub fn bind_tcp(self, address: SocketAddr) -> i32 {
        let address = SocketStorage::for_address(address);
        with_active_native::<Tcp, _>(self.id, |socket| ffi::uv_tcp_bind(socket, &address, 0))
            .unwrap_or(INVALID.0)
    }

    /// Gives a pipe its name. One that is too long is refused and not cut.
    pub fn bind_pipe(self, name: &CStr) -> i32 {
        const NO_TRUNCATE: u32 = 1;
        let bytes = name.to_bytes();
        with_active_native::<Pipe, _>(self.id, |pipe| {
            // SAFETY: an active pipe; libuv copies the name before it returns.
            unsafe { ffi::uv_pipe_bind2(pipe, bytes.as_ptr(), bytes.len(), NO_TRUNCATE) }
        })
        .unwrap_or(INVALID.0)
    }

    /// Waits for clients of a pipe or socket that has its address. `clients` runs from the loop for each of
    /// them with the status, and takes it with `accept`.
    pub fn listen(self, backlog: i32, clients: impl Fn(i32) + 'static) -> i32 {
        if self.kind != HandleKind::Pipe && !self.is_tcp() {
            return INVALID.0;
        }
        let clients: Rc<dyn Fn(i32)> = Rc::new(clients);
        let previous = match with_active(self.id, self.kind, |entry| entry.clients.replace(clients))
        {
            Ok(previous) => previous,
            Err(error) => return error.0,
        };
        drop(previous);
        with_active_stream(self.id, self.kind, |server| {
            ffi::uv_listen(server, backlog, connection)
        })
        .unwrap_or(INVALID.0)
    }

    /// The port that a socket has, which the system chose when its address had none.
    pub fn port(self) -> Option<u16> {
        if !self.is_tcp() {
            return None;
        }
        SocketStorage::filled(|storage, len| {
            with_active_native::<Tcp, _>(self.id, |socket| {
                // SAFETY: an active socket; `len` is initialized to `SocketStorage` size.
                unsafe { ffi::uv_tcp_getsockname(socket, storage, len) }
            })
            .unwrap_or(INVALID.0)
        })
        .map(|address| address.port())
    }

    /// The next client of a listening server as a stream of its own.
    pub fn accept(self) -> UvResult<Self> {
        let has_clients = with_active(self.id, self.kind, |entry| entry.clients.is_some())?;
        if !has_clients {
            return Err(INVALID);
        }
        let client = if self.is_tcp() {
            Self::tcp()?
        } else {
            Self::pipe()?
        };
        let status = match with_active_accept(self.id, client.id, self.kind, |server, client| {
            ffi::uv_accept(server, client)
        }) {
            Ok(status) => status,
            Err(error) => {
                client.close(|| {});
                return Err(error);
            }
        };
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

fn submitted<T>(result: UvResult<Result<(), (UvError, T)>>) -> i32 {
    match result {
        Ok(Ok(())) => 0,
        Ok(Err((error, payload))) => {
            drop(payload);
            error.0
        }
        Err(error) => error.0,
    }
}

const UV_CONNECT: i32 = 2;
const UV_WRITE: i32 = 3;

/// A write that libuv has not finished: the bytes it reads from, and what runs when it is done with them.
struct Write {
    bytes: Rc<Vec<u8>>,
    done: Box<dyn FnOnce(i32)>,
}

struct Connect(Box<dyn FnOnce(i32)>);

extern "C" fn written(request: DoneReq<'_>, status: i32) {
    run_trampoline(|| {
        // SAFETY: libuv completes each `Write` request that `write` submitted exactly once.
        let write = unsafe { Request::<Write>::take(request) }.data;
        drop(write.bytes);
        (write.done)(status);
    });
}

extern "C" fn connected(request: DoneReq<'_>, status: i32) {
    run_trampoline(|| {
        // SAFETY: libuv completes each `Connect` request that a connect submitted exactly once.
        let connect = unsafe { Request::<Connect>::take(request) }.data;
        (connect.0)(status);
    });
}

extern "C" fn connection(handle: Native<'_, Stream>, status: i32) {
    run_trampoline(|| {
        let id = handle_id(handle.any());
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
            Buffer::new(space.as_mut_ptr(), space.len())
        })
    })
    .flatten()
    .unwrap_or(Buffer::new(ptr::null_mut(), 0))
}

extern "C" fn read_buffer(handle: Native<'_, Stream>, _suggested: usize, buf: &mut Buffer) {
    run_trampoline(|| {
        let id = handle_id(handle.any());
        *buf = lend(id, events(id).and_then(|events| events.space()));
    });
}

extern "C" fn read_complete(handle: Native<'_, Stream>, count: isize, _buf: &Buffer) {
    run_trampoline(|| {
        let id = handle_id(handle.any());
        let mut buffer = with_part(id, |part| part.lent.take()).flatten();
        if let (Some(buffer), Ok(count)) = (&mut buffer, usize::try_from(count)) {
            buffer.filled(count);
        }
        if let Some(events) = events(id) {
            events.read(buffer, count);
        }
    });
}

extern "C" fn file_idle(handle: Native<'_, Idle>) {
    run_trampoline(|| {
        let id = handle_id(handle.any());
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
