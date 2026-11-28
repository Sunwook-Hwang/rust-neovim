//! Owned libuv handles and requests. The legacy editor loop drives completion.

pub(in crate::runtime_rs::uv) mod fs_event;
pub(in crate::runtime_rs::uv) mod signal;
pub(in crate::runtime_rs::uv) mod stream;
pub(in crate::runtime_rs::uv) mod timer;
pub(in crate::runtime_rs::uv) mod work;

use super::{ffi, raw_main_loop};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    registry::{HandleId, UvRegistry},
};
use core::{ffi::c_void, ptr::NonNull};
use std::{
    alloc::{Layout, alloc_zeroed, dealloc, handle_alloc_error},
    cell::RefCell,
    io::Write as _,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
};

#[cfg(unix)]
pub(super) const INVALID: UvError = UvError(-22);
#[cfg(windows)]
pub(super) const INVALID: UvError = UvError(-4071);
#[cfg(unix)]
const NO_SLOTS: UvError = UvError(-28);
#[cfg(windows)]
const NO_SLOTS: UvError = UvError(-4055);

pub(super) fn status(code: i32) -> UvResult<()> {
    UvError::from_status(code).map(|_| ())
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(in crate::runtime_rs::uv) enum HandleKind {
    FsEvent = 3,
    Pipe = 7,
    Process = 10,
    Tcp = 12,
    Timer = 13,
    Signal = 16,
}

struct Storage {
    ptr: NonNull<c_void>,
    layout: Layout,
}

impl Storage {
    fn new(len: usize) -> Self {
        // Libuv requires at least the alignment of its public handle types.
        let layout = Layout::from_size_align(len, 16).expect("libuv reported invalid storage size");
        assert_ne!(len, 0, "libuv reported empty storage");
        // SAFETY: layout has positive capacity and valid alignment.
        let raw = unsafe { alloc_zeroed(layout) };
        let ptr = NonNull::new(raw.cast()).unwrap_or_else(|| handle_alloc_error(layout));
        Self { ptr, layout }
    }

    fn ptr(&self) -> *mut c_void {
        self.ptr.as_ptr()
    }
}

impl Drop for Storage {
    fn drop(&mut self) {
        // SAFETY: ptr and layout are the unchanged allocation pair, with a single owner.
        unsafe { dealloc(self.ptr.as_ptr().cast(), self.layout) };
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

type ReadCallback = Box<dyn FnMut(UvResult<Option<&[u8]>>)>;
type FsCallback = Box<dyn FnMut(fs_event::FsEventResult)>;

enum EventCallback {
    Timer(Box<dyn FnMut()>),
    Signal(Box<dyn FnMut(i32)>),
    FsEvent(FsCallback),
    Connection(Box<dyn FnMut(UvResult<()>)>),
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
    reader: CallbackSlot<ReadCallback>,
    close: Option<Box<dyn FnOnce()>>,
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
pub(crate) fn attach_if_main(editor_loop: *mut c_void) {
    if editor_loop == raw_main_loop() {
        MAIN.with_borrow_mut(|state| {
            state.attached = true;
            state.closing = false;
        });
    }
}

pub(crate) fn close_if_main(editor_loop: *mut c_void) {
    if editor_loop != raw_main_loop() {
        return;
    }
    let started = MAIN.with_borrow_mut(|state| {
        if !state.attached || state.closing {
            return false;
        }
        state.closing = true;
        for entry in state.handles.entries_mut() {
            begin_close(entry);
        }
        true
    });
    if started {
        callback_boundary(crate::runtime_rs::uv::discard_scheduled);
        callback_boundary(crate::runtime_rs::process::discard_processes);
        // Background parses start only from the Steel highlighter; the Lua-only binary links none of it.
        #[cfg(feature = "steel")]
        callback_boundary(crate::runtime_rs::treesitter::editor::discard_bg_parses);
    }
}

pub(in crate::runtime_rs::uv) fn with_loop<T>(
    call: impl FnOnce(*mut c_void) -> UvResult<T>,
) -> UvResult<T> {
    if MAIN.with_borrow(|state| state.attached && !state.closing) {
        call(raw_main_loop())
    } else {
        Err(INVALID)
    }
}

pub(super) fn can_dispatch() -> bool {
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

pub(super) fn fast_callback_boundary(callback: impl FnOnce()) {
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
        // SAFETY: kind is one of libuv's public handle types.
        let raw = Storage::new(unsafe { ffi::uv_handle_size(kind as i32) });
        let ptr = raw.ptr();
        let id = MAIN
            .with_borrow_mut(|state| {
                state.handles.insert(Entry {
                    raw,
                    kind,
                    state: HandleState::Active,
                    event: CallbackSlot::new(),
                    reader: CallbackSlot::new(),
                    close: None,
                })
            })
            .ok_or(NO_SLOTS)?;
        // The backend initializer is synchronous and does not dispatch callbacks before returning.
        let result = status(init(loop_, ptr));
        // SAFETY: ptr points to a zero-initialized allocation large enough for this handle.
        // A failed uv_spawn can still initialize a live process handle.
        let initialized = result.is_ok()
            || kind == HandleKind::Process
                && unsafe { ffi::uv_handle_get_type(ptr) } == kind as i32;
        if initialized {
            // SAFETY: the handle is initialized and lives through its close callback.
            unsafe { ffi::uv_handle_set_data(ptr, ptr::without_provenance_mut(id.token())) };
            if result.is_err() {
                close_handle(id, kind);
            }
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

fn active_kind(id: HandleId) -> Option<HandleKind> {
    MAIN.with_borrow_mut(|state| {
        let entry = state.handles.get_mut(id)?;
        (entry.state == HandleState::Active).then_some(entry.kind)
    })
}

pub(in crate::runtime_rs::uv) fn is_closing_handle(id: HandleId, kind: HandleKind) -> bool {
    handle_ptr(id, kind).is_err()
}

pub(in crate::runtime_rs::uv) unsafe fn handle_id(raw: *mut c_void) -> Option<HandleId> {
    // SAFETY: the caller provides an initialized handle in a backend callback.
    let token = unsafe { ffi::uv_handle_get_data(raw) }.addr();
    HandleId::from_token(token)
}

pub(in crate::runtime_rs::uv) fn on_close(
    id: HandleId,
    kind: HandleKind,
    callback: impl FnOnce() + 'static,
) -> UvResult<()> {
    let previous = with_active(id, kind, |entry| entry.close.replace(Box::new(callback)))?;
    drop(previous);
    Ok(())
}

pub(in crate::runtime_rs::uv) fn close_handle(id: HandleId, kind: HandleKind) {
    let _ = with_active(id, kind, begin_close);
}

fn begin_close(entry: &mut Entry) {
    if entry.state == HandleState::Active {
        entry.state = HandleState::Closing;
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
        if let Some(mut entry) = entry
            && let Some(callback) = entry.close.take()
        {
            callback();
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

pub(super) struct Request<T> {
    _raw: Storage,
    pub(super) data: T,
}

impl<T: 'static> Request<T> {
    pub(super) fn submit(
        kind: i32,
        data: T,
        call: impl FnOnce(*mut c_void) -> i32,
    ) -> UvResult<()> {
        // SAFETY: each request kind below is a valid libuv request type.
        let raw = Storage::new(unsafe { ffi::uv_req_size(kind) });
        let req = raw.ptr();
        let data = Box::into_raw(Box::new(Self { _raw: raw, data }));
        // SAFETY: libuv reserves the data field for users before submission.
        unsafe { ffi::uv_req_set_data(req, data.cast()) };
        let result = status(call(req));
        if result.is_err() {
            // SAFETY: libuv does not deliver the callback on submission failure.
            drop(unsafe { Self::take(req) });
        }
        result
    }

    pub(super) unsafe fn take(req: *mut c_void) -> Box<Self> {
        // SAFETY: the caller is the unique consumer, and submit wrote this exact box pointer.
        unsafe { Box::from_raw(ffi::uv_req_get_data(req).cast()) }
    }
}
