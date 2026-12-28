//! Owned libuv handles and requests. The legacy editor loop drives completion.

pub(in crate::runtime_rs::uv) mod pipe;
pub(in crate::runtime_rs::uv) mod process;
pub(in crate::runtime_rs::uv) mod signal;
pub(crate) mod stream;
pub(in crate::runtime_rs::uv) mod timer;
pub(in crate::runtime_rs::uv) mod wakeup;

use super::{
    ffi::{
        self, Async, ConnectReq, DoneReq, Fresh, GetAddrInfoReq, Handle, Idle, Loop, Native, Open,
        Pipe, Process, ReadyReq, Req, Signal, Stream, Tcp, Timer, Tty, WriteReq,
    },
    raw_main_loop,
};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    luv_stream::Buffer,
    registry::{HandleId, UvRegistry},
};
use core::{
    ffi::c_void,
    ptr::{self, NonNull},
};
use reovim_base::cstr_arg::CStrArg;
use std::{
    cell::{RefCell, UnsafeCell},
    io::Write as _,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

#[cfg(unix)]
pub const INVALID: UvError = UvError(-22);
#[cfg(windows)]
pub const INVALID: UvError = UvError(-4071);
#[cfg(unix)]
const NO_SLOTS: UvError = UvError(-28);
#[cfg(windows)]
const NO_SLOTS: UvError = UvError(-4055);

pub fn status(code: i32) -> UvResult<()> {
    UvError::from_status(code).map(|_| ())
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(in crate::runtime_rs::uv) enum HandleKind {
    Async = 1,
    Idle = 6,
    Pipe = 7,
    Process = 10,
    Tcp = 12,
    Timer = 13,
    Tty = 14,
    Signal = 16,
}

pub(in crate::runtime_rs::uv) trait HandleMeta {
    const KIND: HandleKind;
}

impl HandleMeta for Async {
    const KIND: HandleKind = HandleKind::Async;
}
impl HandleMeta for Idle {
    const KIND: HandleKind = HandleKind::Idle;
}
impl HandleMeta for Pipe {
    const KIND: HandleKind = HandleKind::Pipe;
}
impl HandleMeta for Process {
    const KIND: HandleKind = HandleKind::Process;
}
impl HandleMeta for Tcp {
    const KIND: HandleKind = HandleKind::Tcp;
}
impl HandleMeta for Timer {
    const KIND: HandleKind = HandleKind::Timer;
}
impl HandleMeta for Tty {
    const KIND: HandleKind = HandleKind::Tty;
}
impl HandleMeta for Signal {
    const KIND: HandleKind = HandleKind::Signal;
}

#[repr(C, align(16))]
struct Align16(UnsafeCell<[u8; 16]>);

pub(in crate::runtime_rs::uv) struct Storage(Box<[Align16]>);

impl Storage {
    pub(in crate::runtime_rs::uv) fn new(len: usize) -> Self {
        assert_ne!(len, 0, "libuv reported empty storage");
        // Libuv requires at least the alignment of its public handle types.
        let blocks = len.div_ceil(16);
        let mut storage = Vec::with_capacity(blocks);
        storage.resize_with(blocks, || Align16(UnsafeCell::new([0; 16])));
        Self(storage.into_boxed_slice())
    }

    pub(in crate::runtime_rs::uv) fn ptr(&self) -> *mut c_void {
        self.0.as_ptr().cast_mut().cast()
    }

    pub(in crate::runtime_rs::uv) fn non_null(&self) -> NonNull<c_void> {
        NonNull::from(&self.0[0]).cast()
    }
}

struct CallbackSlot<T> {
    version: u64,
    callback: Option<T>,
}

impl<T> CallbackSlot<T> {
    const fn new() -> Self {
        Self {
            version: 0,
            callback: None,
        }
    }

    fn replace(&mut self, callback: Option<T>) -> Option<T> {
        self.version = self.version.wrapping_add(1);
        core::mem::replace(&mut self.callback, callback)
    }

    fn take(&mut self) -> Option<(u64, T)> {
        self.callback
            .take()
            .map(|callback| (self.version, callback))
    }
}

enum EventCallback {
    Timer(Box<dyn FnMut()>),
    Signal(Box<dyn FnMut(i32)>),
    Wakeup(Box<dyn FnMut()>),
    Exit(Box<dyn FnOnce(i64, i32)>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HandleState {
    Active,
    Closing,
}

struct Entry {
    raw: Storage,
    kind: HandleKind,
    state: HandleState,
    event: CallbackSlot<EventCallback>,
    /// Runs once when libuv has let go of the handle.
    closed: Option<Box<dyn FnOnce()>>,
    /// What other threads wake this handle with.
    waker: Option<wakeup::Waker>,
    /// Set for a byte stream of the editor.
    stream: Option<pipe::StreamPart>,
    /// Hears of each client of a server.
    clients: Option<Rc<dyn Fn(i32)>>,
}

struct MainRegistry {
    attached: bool,
    closing: bool,
    handles: UvRegistry<Entry>,
}

thread_local! {
    static MAIN: RefCell<MainRegistry> = const { RefCell::new(MainRegistry {
        attached: false,
        closing: false,
        handles: UvRegistry::new(),
    }) };
}

// The editor's legacy Loop embeds uv_loop_t at offset zero.
pub fn attach_if_main(editor_loop: *mut c_void) {
    if editor_loop == raw_main_loop() {
        MAIN.with_borrow_mut(|state| {
            state.attached = true;
            state.closing = false;
        });
    }
}

pub fn close_if_main(editor_loop: *mut c_void) {
    if editor_loop != raw_main_loop() {
        return;
    }
    let started = MAIN.with_borrow_mut(|state| {
        if !state.attached || state.closing {
            return false;
        }
        state.closing = true;
        for entry in state.handles.entries_mut() {
            if !entry.is_stream() {
                begin_close(entry);
            }
        }
        true
    });
    if started {
        callback_boundary(crate::runtime_rs::uv::discard_scheduled);
    }
}

pub fn with_loop<T>(call: impl FnOnce(Loop<'_>) -> UvResult<T>) -> UvResult<T> {
    if MAIN.with_borrow(|state| state.attached && !state.closing) {
        let raw = NonNull::new(raw_main_loop()).expect("the main loop is a static");
        // SAFETY: the main loop is attached and not closing for the duration of this synchronous call.
        let loop_ = unsafe { Loop::from_raw(raw) };
        call(loop_)
    } else {
        Err(INVALID)
    }
}

pub fn can_dispatch() -> bool {
    MAIN.with_borrow(|state| state.attached && !state.closing)
}

fn report_panic() {
    let _ = std::io::stderr().write_all(b"Error in editor UV callback: Rust callback panicked\n");
}

fn drop_panic_payload(payload: Box<dyn core::any::Any + Send>) {
    if let Err(nested) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
        // A custom panic payload can panic in Drop again; do not unwind across C.
        core::mem::forget(nested);
    }
}

pub(in crate::runtime_rs::uv) fn callback_boundary(callback: impl FnOnce()) {
    if let Err(payload) = catch_unwind(AssertUnwindSafe(callback)) {
        drop_panic_payload(payload);
        report_panic();
    }
}

pub fn fast_callback_boundary(callback: impl FnOnce()) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let _fast = crate::script::FastCallbackGuard::enter();
        callback();
    }));
    if let Err(payload) = result {
        let message = crate::script::native::panic_message(payload.as_ref());
        drop_panic_payload(payload);
        if can_dispatch() {
            callback_boundary(|| crate::script::queue_error("Rust UV callback", &message));
        } else {
            report_panic();
        }
    }
}

pub(in crate::runtime_rs::uv) fn register_handle<K: HandleMeta>(
    init: impl FnOnce(Loop<'_>, Fresh<'_, K>) -> i32,
) -> UvResult<HandleId> {
    with_loop(|loop_| {
        let raw = Storage::new(ffi::uv_handle_size(K::KIND as i32));
        let (id, ptr) = MAIN
            .with_borrow_mut(|state| {
                let id = state.handles.insert(Entry {
                    raw,
                    kind: K::KIND,
                    state: HandleState::Active,
                    event: CallbackSlot::new(),
                    closed: None,
                    waker: None,
                    stream: None,
                    clients: None,
                })?;
                let ptr = state.handles.get_mut(id)?.raw.non_null();
                Some((id, ptr))
            })
            .ok_or(NO_SLOTS)?;
        // SAFETY: `ptr` is zeroed, 16-byte aligned storage of `uv_handle_size(K::KIND)` owned by
        // the registry entry until `handle_closed` reclaims it; `init` does not dispatch callbacks.
        let fresh = unsafe { Fresh::<K>::from_raw(ptr) };
        let result = status(init(loop_, fresh));
        if result.is_ok() {
            // SAFETY: `init` succeeded, so `ptr` is an initialized handle of kind `K` live through
            // its close callback.
            let handle = unsafe { Native::<K>::from_raw(ptr) };
            ffi::uv_handle_set_data_typed(handle.any(), ptr::without_provenance_mut(id.token()));
        } else {
            let entry = MAIN.with_borrow_mut(|state| state.handles.remove(id));
            drop(entry);
        }
        result.map(|_| id)
    })
}

fn with_active<T>(
    id: HandleId,
    kind: HandleKind,
    call: impl FnOnce(&mut Entry) -> T,
) -> UvResult<T> {
    MAIN.with_borrow_mut(|state| match state.handles.get_mut(id) {
        Some(entry) if entry.kind == kind && entry.state == HandleState::Active => Ok(call(entry)),
        _ => Err(INVALID),
    })
}

pub(in crate::runtime_rs::uv) fn with_active_native<K: HandleMeta, T>(
    id: HandleId,
    call: impl FnOnce(Native<'_, K>) -> T,
) -> UvResult<T> {
    with_active(id, K::KIND, |entry| {
        // SAFETY: `entry` is active and has kind `K::KIND`; its storage lives through `call`.
        let handle = unsafe { Native::<K>::from_raw(entry.raw.non_null()) };
        call(handle)
    })
}

pub(in crate::runtime_rs::uv) fn with_active_open<K: HandleMeta, T>(
    id: HandleId,
    call: impl FnOnce(Open<'_, K>) -> T,
) -> UvResult<T> {
    with_active(id, K::KIND, |entry| {
        // SAFETY: `entry.state == HandleState::Active` guarantees the handle is not closing.
        let handle = unsafe { Open::<K>::from_raw(entry.raw.non_null()) };
        call(handle)
    })
}

pub(in crate::runtime_rs::uv) fn with_active_stream<T>(
    id: HandleId,
    kind: HandleKind,
    call: impl FnOnce(Native<'_, Stream>) -> T,
) -> UvResult<T> {
    if !matches!(kind, HandleKind::Pipe | HandleKind::Tcp | HandleKind::Tty) {
        return Err(INVALID);
    }
    with_active(id, kind, |entry| {
        // SAFETY: `kind` is Pipe, Tcp, or Tty (all `uv_stream_t` subtypes) and `entry` is active.
        let stream = unsafe { Native::<Stream>::from_raw(entry.raw.non_null()) };
        call(stream)
    })
}

pub(in crate::runtime_rs::uv) fn with_active_accept<T>(
    server_id: HandleId,
    client_id: HandleId,
    kind: HandleKind,
    call: impl FnOnce(Native<'_, Stream>, Open<'_, Stream>) -> T,
) -> UvResult<T> {
    if !matches!(kind, HandleKind::Pipe | HandleKind::Tcp) {
        return Err(INVALID);
    }
    MAIN.with_borrow_mut(|state| {
        let server_ptr = match state.handles.get_mut(server_id) {
            Some(entry)
                if entry.kind == kind
                    && entry.state == HandleState::Active
                    && entry.clients.is_some() =>
            {
                entry.raw.non_null()
            }
            _ => return Err(INVALID),
        };
        let client_ptr = match state.handles.get_mut(client_id) {
            Some(entry) if entry.kind == kind && entry.state == HandleState::Active => {
                entry.raw.non_null()
            }
            _ => return Err(INVALID),
        };
        // SAFETY: both entries are active stream handles of `kind` in `MAIN`, and `uv_accept`
        // does not invoke callbacks synchronously.
        let (server, client) = unsafe {
            (
                Native::<Stream>::from_raw(server_ptr),
                Open::<Stream>::from_raw(client_ptr),
            )
        };
        Ok(call(server, client))
    })
}

pub(in crate::runtime_rs::uv) fn handle_ptr(
    id: HandleId,
    kind: HandleKind,
) -> UvResult<*mut c_void> {
    with_active(id, kind, |entry| entry.raw.ptr())
}

pub(in crate::runtime_rs::uv) fn handle_id(raw: Native<'_>) -> Option<HandleId> {
    let token = ffi::uv_handle_get_data(raw).addr();
    HandleId::from_token(token)
}

pub(in crate::runtime_rs::uv) fn close_handle(id: HandleId, kind: HandleKind) {
    let _ = with_active(id, kind, begin_close);
}

/// Closes the handle and runs `closed` from the loop when that is done. A handle that is closing already
/// keeps what it has.
fn close_handle_then(id: HandleId, kind: HandleKind, closed: Box<dyn FnOnce()>) {
    let _ = with_active(id, kind, |entry| {
        entry.closed = Some(closed);
        begin_close(entry);
    });
}

fn begin_close(entry: &mut Entry) {
    if entry.state == HandleState::Active {
        entry.state = HandleState::Closing;
        if let Some(waker) = entry.waker.take() {
            waker.disarm();
        }
        // SAFETY: only active registry entries submit uv_close. The close callback owns reclamation.
        unsafe {
            ffi::uv_close_typed(
                Open::<Handle>::from_raw(entry.raw.non_null()),
                Some(handle_closed),
            );
        }
    }
}

extern "C" fn handle_closed(raw: Native<'_>) {
    callback_boundary(|| {
        let Some(id) = handle_id(raw) else {
            return;
        };
        let entry = MAIN.with_borrow_mut(|state| state.handles.remove(id));
        if let Some(closed) = entry.and_then(|mut entry| entry.closed.take()) {
            closed();
        }
    });
}

fn update_callback<T>(
    id: HandleId,
    kind: HandleKind,
    field: impl FnOnce(&mut Entry) -> &mut CallbackSlot<T>,
    callback: Option<T>,
) -> UvResult<()> {
    let previous = with_active(id, kind, |entry| field(entry).replace(callback))?;
    drop(previous);
    Ok(())
}

fn dispatch<T>(
    id: HandleId,
    kind: HandleKind,
    field: impl Fn(&mut Entry) -> &mut CallbackSlot<T>,
    callback: impl FnOnce(&mut T),
) {
    if !can_dispatch() {
        return;
    }
    let Ok(Some((version, mut current))) = with_active(id, kind, |entry| field(entry).take())
    else {
        return;
    };
    fast_callback_boundary(|| callback(&mut current));
    let mut current = Some(current);
    MAIN.with_borrow_mut(|state| {
        let Some(entry) = state.handles.get_mut(id) else {
            return;
        };
        let field = field(entry);
        // A reentrant start/stop replaced this slot. Keep the newer registration. Otherwise
        // restore it even if close was requested, so the close callback owns final teardown.
        if field.version == version {
            field.callback = current.take();
        }
    });
}

pub(in crate::runtime_rs::uv) trait ReqMeta {
    const KIND: i32;
}

impl ReqMeta for ConnectReq {
    const KIND: i32 = 2;
}
impl ReqMeta for WriteReq {
    const KIND: i32 = 3;
}
impl ReqMeta for GetAddrInfoReq {
    const KIND: i32 = 8;
}

pub(super) enum RequestOp<'a> {
    TcpConnect {
        socket: Open<'a, Tcp>,
        address: &'a stream::SocketStorage,
        cb: ffi::OnDone,
    },
    PipeConnect {
        pipe: Open<'a, Pipe>,
        name: CStrArg<'a>,
        cb: ffi::OnDone,
    },
    GetAddrInfo {
        loop_: Loop<'a>,
        cb: extern "C" fn(DoneReq<'_>, i32, *mut c_void),
        node: Option<CStrArg<'a>>,
        service: Option<CStrArg<'a>>,
        hints: &'a ffi::AddrHintsNative,
    },
}

impl RequestOp<'_> {
    fn kind(&self) -> i32 {
        match self {
            Self::TcpConnect { .. } | Self::PipeConnect { .. } => ConnectReq::KIND,
            Self::GetAddrInfo { .. } => GetAddrInfoReq::KIND,
        }
    }
}

pub(super) enum RequestPayload {
    Write {
        bytes: Rc<Vec<u8>>,
        done: Box<dyn FnOnce(i32)>,
    },
    Connect(Box<dyn FnOnce(i32)>),
    TcpConnect(Box<dyn FnOnce(UvResult<()>)>),
    Dns(super::os::DnsCompletion),
}

pub(super) struct Request {
    _raw: Storage,
    data: RequestPayload,
}

impl Request {
    /// Allocates pinned request storage of `kind` and binds `Box<Self>` into `req->data`.
    fn alloc_raw(kind: i32, data: RequestPayload) -> NonNull<c_void> {
        let raw = Storage::new(ffi::uv_req_size(kind));
        let boxed = Box::new(Self { _raw: raw, data });
        let req = boxed._raw.non_null();
        let data = Box::into_raw(boxed);
        // SAFETY: `req` is freshly allocated with `uv_req_size(kind)` bytes and `data` is the
        // sole `Box<Self>` owned by this request until `take` reclaims it.
        unsafe { ffi::uv_req_set_data_typed(Req::from_raw(req), data.cast()) };
        req
    }

    /// Allocates and submits a typed libuv request directly to libuv. On synchronous submission
    /// failure, reclaims and returns the payload alongside the error so the caller can drop it
    /// outside any `MAIN` registry borrow.
    pub(super) fn submit(
        op: RequestOp<'_>,
        data: RequestPayload,
    ) -> Result<(), (UvError, RequestPayload)> {
        let req = Self::alloc_raw(op.kind(), data);
        let code = match op {
            RequestOp::TcpConnect {
                socket,
                address,
                cb,
            } => {
                // SAFETY: `req` has `uv_req_size(ConnectReq)` bytes and stays pinned until `cb`
                // runs or `uv_tcp_connect` rejects it synchronously.
                let ready = unsafe { ReadyReq::<ConnectReq>::from_raw(req) };
                ffi::uv_tcp_connect(ready, socket, address, cb)
            }
            RequestOp::PipeConnect { pipe, name, cb } => {
                // SAFETY: `req` has `uv_req_size(ConnectReq)` bytes and stays pinned until `cb`
                // runs (`uv_pipe_connect` always queues `cb` on `pipe`'s loop).
                let ready = unsafe { ReadyReq::<ConnectReq>::from_raw(req) };
                ffi::uv_pipe_connect(ready, pipe, name, cb);
                0
            }
            RequestOp::GetAddrInfo {
                loop_,
                cb,
                node,
                service,
                hints,
            } => {
                // SAFETY: `req` has `uv_req_size(GetAddrInfoReq)` bytes and stays pinned until `cb`
                // runs or `uv_getaddrinfo` rejects it synchronously.
                let ready = unsafe { ReadyReq::<GetAddrInfoReq>::from_raw(req) };
                ffi::uv_getaddrinfo_async(loop_, ready, cb, node, service, hints)
            }
        };
        if let Err(error) = status(code) {
            // SAFETY: libuv rejected submission synchronously and will not invoke the callback.
            let done = unsafe { DoneReq::from_raw(req) };
            return Err((error, Self::take(done)));
        }
        Ok(())
    }

    /// Allocates and submits a `uv_write` request.
    ///
    /// # Safety
    /// `buf` must point to a valid `Buffer` whose backing bytes stay alive and immutable until `cb`
    /// runs (or this call returns `Err`).
    pub(super) unsafe fn submit_write(
        stream: Native<'_, Stream>,
        buf: *const Buffer,
        cb: ffi::OnDone,
        data: RequestPayload,
    ) -> Result<(), (UvError, RequestPayload)> {
        let req = Self::alloc_raw(WriteReq::KIND, data);
        // SAFETY: `req` has `uv_req_size(WriteReq)` bytes; caller guarantees `buf` validity and
        // backing-slice lifetime through completion.
        let code = unsafe {
            let ready = ReadyReq::<WriteReq>::from_raw(req);
            ffi::uv_write_typed(ready, stream, buf, 1, Some(cb))
        };
        if let Err(error) = status(code) {
            // SAFETY: libuv rejected `uv_write` synchronously and will not invoke `cb`.
            let done = unsafe { DoneReq::from_raw(req) };
            return Err((error, Self::take(done)));
        }
        Ok(())
    }

    /// Reclaims the owned [`RequestPayload`] from a completed libuv request.
    ///
    /// Safe because `DoneReq` is non-`Copy`, consumed once, `uv_req_set_data_typed` is `unsafe`,
    /// and every `ReadyReq` is submitted directly by [`Request::submit`] / [`Request::submit_write`]
    /// storing a `Box<Request>` in `req->data`.
    pub(super) fn take(req: DoneReq<'_>) -> RequestPayload {
        let data = ffi::uv_req_get_data_typed(req.as_req());
        // SAFETY: `DoneReq` is consumed by value once, and `alloc_raw` wrote this exact `Box<Self>`.
        let boxed = unsafe { Box::<Self>::from_raw(data.cast()) };
        boxed.data
    }
}
