//! Owned libuv handles and requests. The legacy editor loop drives completion.

pub(in crate::runtime_rs::uv) mod pipe;
pub(in crate::runtime_rs::uv) mod process;
pub(in crate::runtime_rs::uv) mod signal;
pub(in crate::runtime_rs::uv) mod stream;
pub(in crate::runtime_rs::uv) mod timer;
pub(in crate::runtime_rs::uv) mod wakeup;

use super::{ffi, raw_main_loop};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    registry::{HandleId, UvRegistry},
};
use core::ffi::c_void;
use std::{
    cell::{RefCell, UnsafeCell},
    io::Write as _,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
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

#[repr(C, align(16))]
struct Align16(UnsafeCell<[u8; 16]>);

struct Storage(Box<[Align16]>);

impl Storage {
    fn new(len: usize) -> Self {
        assert_ne!(len, 0, "libuv reported empty storage");
        // Libuv requires at least the alignment of its public handle types.
        let blocks = len.div_ceil(16);
        let mut storage = Vec::with_capacity(blocks);
        storage.resize_with(blocks, || Align16(UnsafeCell::new([0; 16])));
        Self(storage.into_boxed_slice())
    }

    fn ptr(&self) -> *mut c_void {
        self.0.as_ptr().cast_mut().cast()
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

pub fn with_loop<T>(call: impl FnOnce(*mut c_void) -> UvResult<T>) -> UvResult<T> {
    if MAIN.with_borrow(|state| state.attached && !state.closing) {
        call(raw_main_loop())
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

pub(in crate::runtime_rs::uv) fn register_handle(
    kind: HandleKind,
    init: impl FnOnce(*mut c_void, *mut c_void) -> i32,
) -> UvResult<HandleId> {
    with_loop(|loop_| {
        let raw = Storage::new(ffi::uv_handle_size(kind as i32));
        let (id, ptr) = MAIN
            .with_borrow_mut(|state| {
                let id = state.handles.insert(Entry {
                    raw,
                    kind,
                    state: HandleState::Active,
                    event: CallbackSlot::new(),
                    closed: None,
                    waker: None,
                    stream: None,
                    clients: None,
                })?;
                let ptr = state.handles.get_mut(id)?.raw.ptr();
                Some((id, ptr))
            })
            .ok_or(NO_SLOTS)?;
        // The backend initializer is synchronous and does not dispatch callbacks before returning.
        let result = status(init(loop_, ptr));
        if result.is_ok() {
            // SAFETY: the handle is initialized and lives through its close callback.
            unsafe { ffi::uv_handle_set_data(ptr, ptr::without_provenance_mut(id.token())) };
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

pub(in crate::runtime_rs::uv) fn handle_ptr(
    id: HandleId,
    kind: HandleKind,
) -> UvResult<*mut c_void> {
    with_active(id, kind, |entry| entry.raw.ptr())
}

pub(in crate::runtime_rs::uv) unsafe fn handle_id(raw: *mut c_void) -> Option<HandleId> {
    // SAFETY: the caller provides an initialized handle in a backend callback.
    let token = unsafe { ffi::uv_handle_get_data(raw) }.addr();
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
        unsafe { ffi::uv_close(entry.raw.ptr(), Some(handle_closed)) };
    }
}

unsafe extern "C" fn handle_closed(raw: *mut c_void) {
    callback_boundary(|| {
        // SAFETY: libuv passes the still-live handle registered by begin_close.
        let Some(id) = (unsafe { handle_id(raw) }) else {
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

pub struct Request<T> {
    _raw: Storage,
    pub data: T,
}

impl<T: 'static> Request<T> {
    pub fn submit(kind: i32, data: T, call: impl FnOnce(*mut c_void) -> i32) -> UvResult<()> {
        let raw = Storage::new(ffi::uv_req_size(kind));
        let boxed = Box::new(Self { _raw: raw, data });
        let req = boxed._raw.ptr();
        let data = Box::into_raw(boxed);
        // SAFETY: libuv reserves the data field for users before submission.
        unsafe { ffi::uv_req_set_data(req, data.cast()) };
        let result = status(call(req));
        if result.is_err() {
            // SAFETY: libuv does not deliver the callback on submission failure.
            drop(unsafe { Self::take(req) });
        }
        result
    }

    pub unsafe fn take(req: *mut c_void) -> Box<Self> {
        // SAFETY: the caller is the unique consumer, and submit wrote this exact box pointer.
        unsafe { Box::from_raw(ffi::uv_req_get_data(req).cast()) }
    }
}
