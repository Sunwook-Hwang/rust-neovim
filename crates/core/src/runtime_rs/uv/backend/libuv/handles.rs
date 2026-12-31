//! Owned libuv handles and requests. The legacy editor loop drives completion.

pub(in crate::runtime_rs::uv) mod fs_event;
pub(in crate::runtime_rs::uv) mod pipe;
pub(crate) mod process;
pub(in crate::runtime_rs::uv) mod signal;
pub(crate) mod stream;
pub(in crate::runtime_rs::uv) mod timer;
pub(in crate::runtime_rs::uv) mod wakeup;

use super::{
    ffi::{
        self, ClosedHandle, ClosingHandle, FsEvent, Idle, Loop, Native, OpenHandle, Pipe, Process,
        Signal, Stream, Tcp, Timer, Tty,
    },
    raw_main_loop,
};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    registry::{HandleId, UvRegistry},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use std::{
    cell::RefCell,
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
    FsEvent = 3,
    Idle = 6,
    Pipe = 7,
    Process = 10,
    Tcp = 12,
    Timer = 13,
    Tty = 14,
    Signal = 16,
}

pub(in crate::runtime_rs::uv) trait HandleMeta: Sized {
    const KIND: HandleKind;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle;
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>>;
}

impl HandleMeta for FsEvent {
    const KIND: HandleKind = HandleKind::FsEvent;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::FsEvent(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::FsEvent(h) => Some(h),
            _ => None,
        }
    }
}
impl HandleMeta for Idle {
    const KIND: HandleKind = HandleKind::Idle;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::Idle(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::Idle(h) => Some(h),
            _ => None,
        }
    }
}
impl HandleMeta for Pipe {
    const KIND: HandleKind = HandleKind::Pipe;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::Pipe(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::Pipe(h) => Some(h),
            _ => None,
        }
    }
}
impl HandleMeta for Process {
    const KIND: HandleKind = HandleKind::Process;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::Process(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::Process(h) => Some(h),
            _ => None,
        }
    }
}
impl HandleMeta for Tcp {
    const KIND: HandleKind = HandleKind::Tcp;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::Tcp(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::Tcp(h) => Some(h),
            _ => None,
        }
    }
}
impl HandleMeta for Timer {
    const KIND: HandleKind = HandleKind::Timer;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::Timer(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::Timer(h) => Some(h),
            _ => None,
        }
    }
}
impl HandleMeta for Tty {
    const KIND: HandleKind = HandleKind::Tty;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::Tty(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::Tty(h) => Some(h),
            _ => None,
        }
    }
}
impl HandleMeta for Signal {
    const KIND: HandleKind = HandleKind::Signal;
    fn into_live(handle: OpenHandle<Self>) -> LiveHandle {
        LiveHandle::Signal(handle)
    }
    fn borrow_live(handle: &LiveHandle) -> Option<&OpenHandle<Self>> {
        match handle {
            LiveHandle::Signal(h) => Some(h),
            _ => None,
        }
    }
}

pub(in crate::runtime_rs::uv) enum LiveHandle {
    FsEvent(OpenHandle<FsEvent>),
    Async(ffi::AsyncHandle),
    Idle(OpenHandle<Idle>),
    Pipe(OpenHandle<Pipe>),
    Process(OpenHandle<Process>),
    Tcp(OpenHandle<Tcp>),
    Timer(OpenHandle<Timer>),
    Tty(OpenHandle<Tty>),
    Signal(OpenHandle<Signal>),
    Closing(ClosingHandle),
}

impl LiveHandle {
    fn active_kind(&self) -> Option<HandleKind> {
        match self {
            Self::Async(_) => Some(HandleKind::Async),
            Self::FsEvent(_) => Some(HandleKind::FsEvent),
            Self::Idle(_) => Some(HandleKind::Idle),
            Self::Pipe(_) => Some(HandleKind::Pipe),
            Self::Process(_) => Some(HandleKind::Process),
            Self::Tcp(_) => Some(HandleKind::Tcp),
            Self::Timer(_) => Some(HandleKind::Timer),
            Self::Tty(_) => Some(HandleKind::Tty),
            Self::Signal(_) => Some(HandleKind::Signal),
            Self::Closing(_) => None,
        }
    }

    fn as_ptr(&self) -> Option<*mut c_void> {
        match self {
            Self::Async(h) => Some(h.as_ptr()),
            Self::FsEvent(h) => Some(h.as_ptr()),
            Self::Idle(h) => Some(h.as_ptr()),
            Self::Pipe(h) => Some(h.as_ptr()),
            Self::Process(h) => Some(h.as_ptr()),
            Self::Tcp(h) => Some(h.as_ptr()),
            Self::Timer(h) => Some(h.as_ptr()),
            Self::Tty(h) => Some(h.as_ptr()),
            Self::Signal(h) => Some(h.as_ptr()),
            Self::Closing(_) => None,
        }
    }

    fn as_stream(&self) -> Option<Native<'_, Stream>> {
        match self {
            Self::Pipe(h) => Some(h.as_stream()),
            Self::Tcp(h) => Some(h.as_stream()),
            Self::Tty(h) => Some(h.as_stream()),
            _ => None,
        }
    }

    fn begin_close(self, cb: ffi::OnClose) -> ClosingHandle {
        match self {
            Self::Async(h) => h.begin_close(cb),
            Self::FsEvent(h) => h.begin_close(cb),
            Self::Idle(h) => h.begin_close(cb),
            Self::Pipe(h) => h.begin_close(cb),
            Self::Process(h) => h.begin_close(cb),
            Self::Tcp(h) => h.begin_close(cb),
            Self::Timer(h) => h.begin_close(cb),
            Self::Tty(h) => h.begin_close(cb),
            Self::Signal(h) => h.begin_close(cb),
            Self::Closing(closing) => closing,
        }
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

/// Gets the name of the file that changed, if the system says it.
type FsCallback = Box<dyn FnMut(Option<&CStr>)>;

enum EventCallback {
    Timer(Box<dyn FnMut()>),
    Signal(Box<dyn FnMut(i32)>),
    Wakeup(Box<dyn FnMut()>),
    FsEvent(FsCallback),
    Exit(Box<dyn FnOnce(i64, i32)>),
}

struct Entry {
    handle: Option<LiveHandle>,
    event: CallbackSlot<EventCallback>,
    /// Runs once when libuv has let go of the handle.
    closed: Option<Box<dyn FnOnce()>>,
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
        super::main_loop::with_live(call)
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
    init: impl FnOnce(Loop<'_>) -> Result<OpenHandle<K>, i32>,
) -> UvResult<HandleId> {
    with_loop(|loop_| {
        let id = MAIN
            .with_borrow_mut(|state| {
                state.handles.insert(Entry {
                    handle: None,
                    event: CallbackSlot::new(),
                    closed: None,
                    stream: None,
                    clients: None,
                })
            })
            .ok_or(NO_SLOTS)?;
        match init(loop_) {
            Ok(handle) => {
                handle.set_data(ptr::without_provenance_mut(id.token()));
                MAIN.with_borrow_mut(|state| {
                    if let Some(entry) = state.handles.get_mut(id) {
                        entry.handle = Some(K::into_live(handle));
                    }
                });
                Ok(id)
            }
            Err(code) => {
                let entry = MAIN.with_borrow_mut(|state| state.handles.remove(id));
                drop(entry);
                Err(UvError(code))
            }
        }
    })
}

pub(in crate::runtime_rs::uv) fn register_async(
    init: impl FnOnce(Loop<'_>) -> Result<ffi::AsyncHandle, i32>,
) -> UvResult<(HandleId, ffi::AsyncWaker)> {
    with_loop(|loop_| {
        let id = MAIN
            .with_borrow_mut(|state| {
                state.handles.insert(Entry {
                    handle: None,
                    event: CallbackSlot::new(),
                    closed: None,
                    stream: None,
                    clients: None,
                })
            })
            .ok_or(NO_SLOTS)?;
        match init(loop_) {
            Ok(handle) => {
                handle.set_data(ptr::without_provenance_mut(id.token()));
                let waker = handle.waker();
                MAIN.with_borrow_mut(|state| {
                    if let Some(entry) = state.handles.get_mut(id) {
                        entry.handle = Some(LiveHandle::Async(handle));
                    }
                });
                Ok((id, waker))
            }
            Err(code) => {
                let entry = MAIN.with_borrow_mut(|state| state.handles.remove(id));
                drop(entry);
                Err(UvError(code))
            }
        }
    })
}

fn with_active<T>(
    id: HandleId,
    kind: HandleKind,
    call: impl FnOnce(&mut Entry) -> T,
) -> UvResult<T> {
    MAIN.with_borrow_mut(|state| match state.handles.get_mut(id) {
        Some(entry) if entry.handle.as_ref().and_then(LiveHandle::active_kind) == Some(kind) => {
            Ok(call(entry))
        }
        _ => Err(INVALID),
    })
}

pub(in crate::runtime_rs::uv) fn with_active_native<K: HandleMeta, T>(
    id: HandleId,
    call: impl FnOnce(Native<'_, K>) -> T,
) -> UvResult<T> {
    with_active(id, K::KIND, |entry| {
        let handle = entry
            .handle
            .as_ref()
            .and_then(K::borrow_live)
            .expect("active handle matches kind");
        call(handle.as_native())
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
        let stream = entry
            .handle
            .as_ref()
            .and_then(LiveHandle::as_stream)
            .expect("active stream handle");
        call(stream)
    })
}

pub(in crate::runtime_rs::uv) fn with_active_accept<T>(
    server_id: HandleId,
    client_id: HandleId,
    kind: HandleKind,
    call: impl FnOnce(Native<'_, Stream>, Native<'_, Stream>) -> T,
) -> UvResult<T> {
    if !matches!(kind, HandleKind::Pipe | HandleKind::Tcp) {
        return Err(INVALID);
    }
    MAIN.with_borrow(|state| {
        let server = match state.handles.get(server_id) {
            Some(entry)
                if entry.handle.as_ref().and_then(LiveHandle::active_kind) == Some(kind)
                    && entry.clients.is_some() =>
            {
                entry
                    .handle
                    .as_ref()
                    .and_then(LiveHandle::as_stream)
                    .ok_or(INVALID)?
            }
            _ => return Err(INVALID),
        };
        let client = match state.handles.get(client_id) {
            Some(entry)
                if entry.handle.as_ref().and_then(LiveHandle::active_kind) == Some(kind) =>
            {
                entry
                    .handle
                    .as_ref()
                    .and_then(LiveHandle::as_stream)
                    .ok_or(INVALID)?
            }
            _ => return Err(INVALID),
        };
        Ok(call(server, client))
    })
}

pub(in crate::runtime_rs::uv) fn handle_ptr(
    id: HandleId,
    kind: HandleKind,
) -> UvResult<*mut c_void> {
    with_active(id, kind, |entry| {
        entry
            .handle
            .as_ref()
            .and_then(LiveHandle::as_ptr)
            .unwrap_or(ptr::null_mut())
    })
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
    let Some(live) = entry.handle.take() else {
        return;
    };
    match live {
        LiveHandle::Closing(closing) => {
            entry.handle = Some(LiveHandle::Closing(closing));
        }
        open => {
            entry.handle = Some(LiveHandle::Closing(open.begin_close(handle_closed)));
        }
    }
}

extern "C" fn handle_closed(raw: ClosedHandle<'_>) {
    callback_boundary(|| {
        let Some(id) = HandleId::from_token(raw.data().addr()) else {
            return;
        };
        let entry = MAIN.with_borrow_mut(|state| state.handles.remove(id));
        if let Some(mut entry) = entry {
            if let Some(LiveHandle::Closing(closing)) = entry.handle.take() {
                closing.reclaim(raw);
            }
            if let Some(closed) = entry.closed.take() {
                closed();
            }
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
