//! Centralized `libuv` external C bindings and typed handle/loop/request wrappers.

use crate::runtime_rs::uv::backend::libuv::handles::{
    process::SpawnOptions, stream::SocketStorage,
};
use crate::runtime_rs::uv::luv_stream::{Buffer, ReadSpace};
use core::{
    any::Any,
    cell::{RefCell, UnsafeCell},
    ffi::c_void,
    marker::PhantomData,
    ptr::NonNull,
};
use reovim_base::cstr_arg::CStrArg;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

const UV_ASYNC: i32 = 1;
const UV_FS_EVENT: i32 = 3;
const UV_IDLE: i32 = 6;
const UV_PIPE: i32 = 7;
const UV_PROCESS: i32 = 10;
const UV_TCP: i32 = 12;
const UV_TIMER: i32 = 13;
const UV_TTY: i32 = 14;
const UV_SIGNAL: i32 = 16;

const UV_CONNECT: i32 = 2;
const UV_WRITE: i32 = 3;
const UV_GETADDRINFO: i32 = 8;

const RUN_DEFAULT: i32 = 0;

#[repr(C, align(16))]
struct Align16(UnsafeCell<[u8; 16]>);

/// Heap-pinned, 16-byte aligned zeroed storage for a native libuv object.
///
/// It stays on its thread: libuv reads and writes handles, loops and requests without a lock.
pub(crate) struct Storage(Box<[Align16]>, PhantomData<*mut c_void>);

impl Storage {
    pub(crate) fn new(len: usize) -> Self {
        assert_ne!(len, 0, "libuv reported empty storage");
        // Libuv requires at least the alignment of its public handle types.
        let blocks = len.div_ceil(16);
        let mut storage = Vec::with_capacity(blocks);
        storage.resize_with(blocks, || Align16(UnsafeCell::new([0; 16])));
        Self(storage.into_boxed_slice(), PhantomData)
    }

    #[inline]
    pub(crate) fn ptr(&self) -> *mut c_void {
        self.0.as_ptr().cast_mut().cast()
    }

    #[inline]
    fn non_null(&self) -> NonNull<c_void> {
        NonNull::from(&self.0[0]).cast()
    }
}

pub type FsCallback = Option<unsafe extern "C" fn(*mut c_void)>;

/// Marker types for libuv handle kinds checked at compile time.
pub enum Handle {}
pub enum Async {}
pub enum FsEvent {}
pub enum Idle {}
pub enum Pipe {}
pub enum Process {}
pub enum Stream {}
pub enum Tcp {}
pub enum Timer {}
pub enum Tty {}
pub enum Signal {}

/// Marker trait for handle kinds that inherit from `uv_stream_t`.
pub trait IsStream {}
impl IsStream for Pipe {}
impl IsStream for Tcp {}
impl IsStream for Tty {}
impl IsStream for Stream {}

/// An initialized libuv handle of kind `K` that is not freed before `'h` ends.
#[repr(transparent)]
pub struct Native<'h, K = Handle>(NonNull<c_void>, PhantomData<&'h c_void>, PhantomData<K>);

impl<K> Clone for Native<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K> Copy for Native<'_, K> {}

impl<'h, K> Native<'h, K> {
    #[inline]
    pub const fn any(self) -> Native<'h, Handle> {
        Native(self.0, PhantomData, PhantomData)
    }

    #[inline]
    pub const fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }

    #[inline]
    fn open(self) -> Option<Open<'h, K>> {
        (uv_is_closing_typed(self.any()) == 0).then_some(Open(self))
    }

    /// Starts to close this handle, and tells whether it was open: a handle is closed once. `done` runs from its loop
    /// when libuv has let go of its memory, which the owner of the handle frees no earlier.
    pub(crate) fn close(self, done: Option<OnClose>) -> bool {
        let Some(open) = self.any().open() else {
            return false;
        };
        // SAFETY: the handle is not closing yet. Its owner is an `OpenHandle`, which frees the memory only for the
        // `ClosedHandle` that `done` gets, or when its loop has no handle left; else it leaks it.
        unsafe { uv_close_typed(open, done) };
        true
    }
}

impl<'h, K: IsStream> Native<'h, K> {
    #[inline]
    pub const fn as_stream(self) -> Native<'h, Stream> {
        Native(self.0, PhantomData, PhantomData)
    }
}

/// What `call` gives for a handle that is not closing, else `UV_EINVAL`. libuv does not ask itself: it would watch a
/// handle whose memory goes.
fn if_open<'h, K>(handle: Native<'h, K>, call: impl FnOnce(Open<'h, K>) -> i32) -> i32 {
    handle.open().map_or(uv_einval(), call)
}

const fn uv_einval() -> i32 {
    if cfg!(windows) { -4071 } else { -22 }
}

impl Native<'_, Idle> {
    /// Calls `each` in every turn of the loop.
    pub(crate) fn start(self, each: OnEvent<Idle>) -> i32 {
        if_open(self, |idle| uv_idle_start(idle, each))
    }
}

impl Native<'_, Signal> {
    pub(crate) fn start(self, received: OnStatus<Signal>, signum: i32) -> i32 {
        if_open(self, |signal| uv_signal_start(signal, received, signum))
    }
}

impl Native<'_, FsEvent> {
    /// Calls `changed` for what happens in the folder `path`, or to the file.
    pub(crate) fn start(self, changed: OnFsEvent, path: &core::ffi::CStr) -> i32 {
        if_open(self, |watch| {
            uv_fs_event_start(watch, changed, CStrArg::new(path), 0)
        })
    }
}

impl Native<'_, Pipe> {
    /// The pipe takes the descriptor `fd` over when the status is 0.
    pub(crate) fn take_descriptor(self, fd: i32) -> i32 {
        if_open(self, |pipe| uv_pipe_open_typed(pipe, fd))
    }
}

impl Native<'_, Stream> {
    /// `self` becomes the next client of `server`.
    pub(crate) fn accept_from(self, server: Native<'_, Stream>) -> i32 {
        if_open(self, |client| uv_accept(server, client))
    }
}

/// An initialized libuv handle of kind `K` that was not closing a moment ago. Only this module has one, and uses it up
/// in the call right after it asked.
#[repr(transparent)]
struct Open<'h, K = Handle>(Native<'h, K>);

/// Handed exclusively to a `uv_close` callback after libuv has detached the handle from its loop.
#[repr(transparent)]
pub struct ClosedHandle<'h>(NonNull<c_void>, PhantomData<&'h mut c_void>);

impl ClosedHandle<'_> {
    #[inline]
    pub fn data(&self) -> *mut c_void {
        uv_handle_get_data(Native(self.0, PhantomData, PhantomData))
    }

    #[inline]
    pub const fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// Zeroed, aligned storage of at least `uv_handle_size(K)` bytes that libuv has not initialized.
#[repr(transparent)]
pub struct Fresh<'h, K>(NonNull<c_void>, PhantomData<&'h mut c_void>, PhantomData<K>);

impl<K> Fresh<'_, K> {
    #[inline]
    pub const fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// Owns a heap-pinned, initialized libuv handle of kind `K` that has not been passed to `uv_close`.
/// Dropping without closing leaks the pinned storage so libuv never observes a freed handle.
pub struct OpenHandle<K> {
    storage: Option<Storage>,
    _kind: PhantomData<K>,
}

impl<K> Drop for OpenHandle<K> {
    fn drop(&mut self) {
        if let Some(storage) = self.storage.take() {
            core::mem::forget(storage);
        }
    }
}

impl<K> OpenHandle<K> {
    fn init_with(kind_id: i32, init: impl FnOnce(Fresh<'_, K>) -> i32) -> Result<Self, i32> {
        let storage = Storage::new(uv_handle_size(kind_id));
        let code = init(Fresh(storage.non_null(), PhantomData, PhantomData));
        if code == 0 {
            Ok(Self {
                storage: Some(storage),
                _kind: PhantomData,
            })
        } else {
            Err(code)
        }
    }

    #[inline]
    fn non_null(&self) -> NonNull<c_void> {
        self.storage
            .as_ref()
            .expect("OpenHandle is live until closed")
            .non_null()
    }

    #[inline]
    pub fn as_native(&self) -> Native<'_, K> {
        Native(self.non_null(), PhantomData, PhantomData)
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut c_void {
        self.non_null().as_ptr()
    }

    #[inline]
    pub fn set_data(&self, data: *mut c_void) {
        uv_handle_set_data_typed(self.as_native().any(), data);
    }

    /// Starts asynchronous close via `uv_close` and transfers the pinned storage into a
    /// [`ClosingHandle`] that can only be freed once `cb` receives the matching [`ClosedHandle`].
    pub fn begin_close(mut self, cb: OnClose) -> ClosingHandle {
        let storage = self
            .storage
            .take()
            .expect("OpenHandle is live until closed");
        Native::<Handle>(storage.non_null(), PhantomData, PhantomData).close(Some(cb));
        ClosingHandle(Some(storage))
    }

    /// Closes this handle on its loop and runs that to drain the close before freeing storage.
    pub fn close_and_drain(mut self, owner: &mut OwnedLoop, run_mode: i32) {
        let storage = self
            .storage
            .take()
            .expect("OpenHandle is live until closed");
        let native = Native::<Handle>(storage.non_null(), PhantomData, PhantomData);
        if uv_handle_get_loop(native) != owner.as_loop().as_ptr() {
            core::mem::forget(storage);
            panic!("OpenHandle closed on a different loop");
        }
        native.close(None);
        // No handle of the loop is left, open or closing, once `uv_run` returns 0.
        if owner.run(run_mode) != 0 && owner.run(RUN_DEFAULT) != 0 {
            core::mem::forget(storage);
        }
    }
}

impl<K: IsStream> OpenHandle<K> {
    #[inline]
    pub fn as_stream(&self) -> Native<'_, Stream> {
        self.as_native().as_stream()
    }
}

impl OpenHandle<Async> {
    pub fn init_async(loop_: Loop<'_>, cb: OnEvent<Async>) -> Result<Self, i32> {
        Self::init_with(UV_ASYNC, |fresh| uv_async_init_typed(loop_, fresh, cb))
    }
}

/// The address of an open `uv_async_t` shared with cross-thread [`AsyncWaker`] holders.
struct OpenAsync(Native<'static, Async>);

// SAFETY: `uv_async_send` is the one function of libuv that any thread may call, and
// `AsyncWaker::wake` calls no other.
unsafe impl Send for OpenAsync {}

/// Wakes the main loop from any thread. Disarmed structurally before the owning [`AsyncHandle`]
/// begins closing, so a waker that outlives the handle does nothing.
#[derive(Clone)]
pub struct AsyncWaker(Arc<Mutex<Option<OpenAsync>>>);

impl AsyncWaker {
    pub fn wake(&self) {
        if let Some(handle) = &*self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            uv_async_send_typed(handle.0);
        }
    }

    fn disarm(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Owns an open `uv_async_t` paired with its cross-thread [`AsyncWaker`]. Closing or dropping
/// disarms the waker before `uv_close`, making use-after-close from another thread impossible.
pub struct AsyncHandle {
    handle: Option<OpenHandle<Async>>,
    waker: AsyncWaker,
}

impl AsyncHandle {
    pub fn init(loop_: Loop<'_>, cb: OnEvent<Async>) -> Result<Self, i32> {
        let handle = OpenHandle::init_async(loop_, cb)?;
        let target = OpenAsync(Native(handle.non_null(), PhantomData, PhantomData));
        let waker = AsyncWaker(Arc::new(Mutex::new(Some(target))));
        Ok(Self {
            handle: Some(handle),
            waker,
        })
    }

    #[inline]
    pub fn waker(&self) -> AsyncWaker {
        self.waker.clone()
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut c_void {
        self.handle
            .as_ref()
            .expect("AsyncHandle is live until closed")
            .as_ptr()
    }

    #[inline]
    pub fn set_data(&self, data: *mut c_void) {
        self.handle
            .as_ref()
            .expect("AsyncHandle is live until closed")
            .set_data(data);
    }

    pub fn begin_close(mut self, cb: OnClose) -> ClosingHandle {
        self.waker.disarm();
        self.handle
            .take()
            .expect("AsyncHandle is live until closed")
            .begin_close(cb)
    }
}

impl Drop for AsyncHandle {
    fn drop(&mut self) {
        self.waker.disarm();
    }
}

impl OpenHandle<Idle> {
    pub fn init_idle(loop_: Loop<'_>) -> Result<Self, i32> {
        Self::init_with(UV_IDLE, |fresh| uv_idle_init(loop_, fresh))
    }
}

impl OpenHandle<Pipe> {
    pub fn init_pipe(loop_: Loop<'_>, ipc: i32) -> Result<Self, i32> {
        Self::init_with(UV_PIPE, |fresh| uv_pipe_init_typed(loop_, fresh, ipc))
    }
}

impl OpenHandle<Tcp> {
    pub fn init_tcp(loop_: Loop<'_>) -> Result<Self, i32> {
        Self::init_with(UV_TCP, |fresh| uv_tcp_init(loop_, fresh))
    }
}

impl OpenHandle<Timer> {
    pub fn init_timer(loop_: Loop<'_>) -> Result<Self, i32> {
        Self::init_with(UV_TIMER, |fresh| uv_timer_init(loop_, fresh))
    }
}

impl OpenHandle<Tty> {
    pub fn init_tty(loop_: Loop<'_>, fd: i32, readable: i32) -> Result<Self, i32> {
        Self::init_with(UV_TTY, |fresh| {
            uv_tty_init_typed(loop_, fresh, fd, readable)
        })
    }
}

impl OpenHandle<Signal> {
    pub fn init_signal(loop_: Loop<'_>) -> Result<Self, i32> {
        Self::init_with(UV_SIGNAL, |fresh| uv_signal_init(loop_, fresh))
    }
}

impl OpenHandle<FsEvent> {
    pub fn init_fs_event(loop_: Loop<'_>) -> Result<Self, i32> {
        Self::init_with(UV_FS_EVENT, |fresh| uv_fs_event_init(loop_, fresh))
    }
}

impl OpenHandle<Process> {
    /// Starts a process and gives its handle with the status. Libuv links the handle into `loop_` even when the
    /// process does not start, so it must be closed in both cases.
    pub(crate) fn spawn(loop_: Loop<'_>, options: &SpawnOptions<'_>) -> (Self, i32) {
        let storage = Storage::new(uv_handle_size(UV_PROCESS));
        let fresh = Fresh(storage.non_null(), PhantomData, PhantomData);
        let code = uv_spawn(loop_, fresh, options);
        (
            Self {
                storage: Some(storage),
                _kind: PhantomData,
            },
            code,
        )
    }
}

/// Pinned storage of a handle after `uv_close` has started. Dropping without [`Self::reclaim`]
/// leaks the storage rather than freeing it before libuv's close callback runs.
pub struct ClosingHandle(Option<Storage>);

impl ClosingHandle {
    /// Frees the handle storage after verifying `closed` is this exact handle.
    pub fn reclaim(mut self, closed: ClosedHandle<'_>) {
        if let Some(storage) = self.0.take()
            && storage.ptr() != closed.as_ptr()
        {
            core::mem::forget(storage);
            panic!("ClosingHandle reclaimed with a different ClosedHandle");
        }
    }
}

impl Drop for ClosingHandle {
    fn drop(&mut self) {
        if let Some(storage) = self.0.take() {
            core::mem::forget(storage);
        }
    }
}

/// An initialized `uv_loop_t` that is not closed before `'l` ends.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Loop<'l>(NonNull<c_void>, PhantomData<&'l c_void>);

impl Loop<'_> {
    #[inline]
    pub const fn as_ptr(self) -> *mut c_void {
        self.0.as_ptr()
    }
}

/// Zeroed, aligned storage of at least `uv_loop_size()` bytes before `uv_loop_init`.
#[repr(transparent)]
pub struct FreshLoop<'l>(NonNull<c_void>, PhantomData<&'l mut c_void>);

enum LoopStorage {
    Heap(Storage),
    Static(NonNull<c_void>),
}

impl LoopStorage {
    #[inline]
    fn non_null(&self) -> NonNull<c_void> {
        match self {
            Self::Heap(storage) => storage.non_null(),
            Self::Static(raw) => *raw,
        }
    }
}

/// Owns a pinned, initialized `uv_loop_t` (either heap-allocated for a private loop or backed by
/// the static editor `main_loop`). If `uv_loop_close` reports `UV_EBUSY` on a heap loop, the
/// storage is leaked rather than freed while handles still point back to the loop.
pub struct OwnedLoop(Option<LoopStorage>);

impl OwnedLoop {
    pub fn new() -> Result<Self, i32> {
        let storage = Storage::new(uv_loop_size());
        let status = uv_loop_init_typed(FreshLoop(storage.non_null(), PhantomData));
        if status != 0 {
            return Err(status);
        }
        Ok(Self(Some(LoopStorage::Heap(storage))))
    }

    fn init_static_main() -> Result<Self, i32> {
        assert!(
            uv_loop_size() <= core::mem::size_of_val(&crate::startup::globals_retired::main_loop),
            "static main_loop storage is smaller than uv_loop_size()"
        );
        let raw = NonNull::new(crate::startup::globals_retired::main_loop.get().cast())
            .expect("the main loop is a static");
        let status = uv_loop_init_typed(FreshLoop(raw, PhantomData));
        if status != 0 {
            return Err(status);
        }
        let loop_ = Loop(raw, PhantomData);
        // `data` is the first field of `uv_loop_t`; handles find the editor `Loop` there.
        uv_loop_set_data(loop_, raw.as_ptr());
        Ok(Self(Some(LoopStorage::Static(raw))))
    }

    #[inline]
    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    #[inline]
    pub fn as_loop(&self) -> Loop<'_> {
        let storage = self.0.as_ref().expect("OwnedLoop is live until closed");
        Loop(storage.non_null(), PhantomData)
    }

    /// Runs the loop, and tells whether it has more to do. No callback of the loop has its owner, so none can run it
    /// from inside.
    pub fn run(&mut self, mode: i32) -> i32 {
        uv_run_typed(self.as_loop(), mode)
    }

    /// Attempts `uv_loop_close`, freeing storage on success and keeping the loop intact on `UV_EBUSY`.
    pub fn try_close(&mut self) -> i32 {
        let Some(storage) = self.0.as_ref() else {
            return 0;
        };
        // SAFETY: `storage` was initialized in `new`/`init_static_main` and has not yet been closed.
        let status = unsafe { uv_loop_close_typed(Loop(storage.non_null(), PhantomData)) };
        if status == 0 {
            let _ = self.0.take();
        }
        status
    }

    pub fn close(mut self) -> i32 {
        self.close_inner()
    }

    fn close_inner(&mut self) -> i32 {
        if matches!(self.0, Some(LoopStorage::Static(_))) {
            // The static main loop is closed explicitly by `MainLoop::close`, never in Drop.
            let _ = self.0.take();
            return 0;
        }
        let status = self.try_close();
        if status != 0
            && let Some(LoopStorage::Heap(storage)) = self.0.take()
        {
            // Handles still attached: leak storage rather than letting them dangle.
            core::mem::forget(storage);
        }
        status
    }
}

impl Drop for OwnedLoop {
    fn drop(&mut self) {
        let _ = self.close_inner();
    }
}

static MAIN_LOOP_CLAIMED: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

thread_local! {
    static WALKED: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

extern "C" fn count_walked(_: Native<'_>, _: *mut c_void) {
    WALKED.set(WALKED.get() + 1);
}

/// Whether `uv_loop_close` would find the loop busy.
fn has_handles(loop_: Loop<'_>) -> bool {
    WALKED.set(0);
    uv_walk(loop_, count_walked, core::ptr::null_mut());
    WALKED.get() != 0 || uv_loop_alive(loop_) != 0
}

struct DepthGuard<'a>(&'a core::cell::Cell<usize>);

impl Drop for DepthGuard<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// Thread-local lifecycle owner for the single static editor `main_loop`.
///
/// Tracks re-entrant `with_live` calls via `depth` so callbacks running inside `uv_run` can
/// borrow `Loop<'_>` without holding a `RefCell` borrow across callbacks, while `close` is
/// structurally prevented from closing the loop while any `with_live` is active.
pub(crate) struct MainLoop {
    owned: RefCell<Option<OwnedLoop>>,
    depth: core::cell::Cell<usize>,
}

impl MainLoop {
    pub const fn new() -> Self {
        Self {
            owned: RefCell::new(None),
            depth: core::cell::Cell::new(0),
        }
    }

    #[inline]
    pub fn is_live(&self) -> bool {
        self.owned.borrow().is_some()
    }

    pub fn init(&self) {
        let mut slot = self.owned.borrow_mut();
        assert!(slot.is_none(), "the main loop is started twice");
        assert!(
            !MAIN_LOOP_CLAIMED.swap(true, core::sync::atomic::Ordering::AcqRel),
            "the main loop is already active on another thread"
        );
        match OwnedLoop::init_static_main() {
            Ok(owned) => *slot = Some(owned),
            Err(status) => {
                MAIN_LOOP_CLAIMED.store(false, core::sync::atomic::Ordering::Release);
                panic!("uv_loop_init failed for main_loop with status {status}");
            }
        }
    }

    pub fn with_live<T>(&self, call: impl FnOnce(Loop<'_>) -> T) -> T {
        let raw = {
            let slot = self.owned.borrow();
            slot.as_ref()
                .expect("the main loop does not run in this thread")
                .0
                .as_ref()
                .expect("OwnedLoop is live until closed")
                .non_null()
        };
        self.depth.set(self.depth.get() + 1);
        let _guard = DepthGuard(&self.depth);
        call(Loop(raw, PhantomData))
    }

    /// Runs the loop. A poll inside of a poll ends the editor before it comes here, as in Neovim. What still runs the
    /// loop inside of a callback does so there too: the end of the editor by a deadly signal, and `uv.run()` of Lua.
    /// libuv goes through its queues and its events so that it finds what an inner run left.
    pub fn run(&self, mode: i32) {
        self.with_live(|loop_| uv_run_typed(loop_, mode));
    }

    /// Closes the main loop if no handle remains (`status != busy`), and tells whether it could.
    ///
    /// A deadly signal ends the editor inside a callback, where `uv_run` still stands on the loop. The loop is
    /// given up without closing it then: the process ends and takes it.
    pub fn close(&self, busy: i32) -> bool {
        if self.depth.get() != 0 {
            let idle = self.with_live(|loop_| !has_handles(loop_));
            if idle {
                drop(self.owned.borrow_mut().take());
            }
            return idle;
        }
        let mut slot = self.owned.borrow_mut();
        let owned = slot
            .as_mut()
            .expect("the main loop does not run in this thread");
        let closed = owned.try_close() != busy;
        if closed {
            *slot = None;
            MAIN_LOOP_CLAIMED.store(false, core::sync::atomic::Ordering::Release);
        }
        closed
    }
}

/// Marker types for libuv request kinds checked at compile time.
pub enum ConnectReq {}
pub enum WriteReq {}
pub enum GetAddrInfoReq {}

/// Borrowed view of a libuv request header (for `uv_req_set_data` / `uv_req_get_data`).
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Req<'r>(NonNull<c_void>, PhantomData<&'r c_void>);

/// Freshly allocated libuv request storage of kind `K` ready for one submission.
#[repr(transparent)]
pub struct ReadyReq<'r, K>(NonNull<c_void>, PhantomData<&'r mut c_void>, PhantomData<K>);

/// Null pointer token for synchronous `uv_fs_*` calls (`loop_ = NULL`, `cb = NULL`).
/// Private field prevents safe code from passing a non-null loop or callback.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct SyncNull(*const c_void);

pub const SYNC_NULL: SyncNull = SyncNull(core::ptr::null());

/// Buffer-count token guaranteed to equal `1`, paired with `&ReadSlice` / `&mut WriteSlice`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct OneBuf(u32);

pub const ONE_BUF: OneBuf = OneBuf(1);

/// Borrowed read-only `uv_buf_t` for synchronous libuv write operations (`uv_try_write`, `uv_fs_write`).
#[repr(C)]
pub struct ReadSlice<'a> {
    #[cfg(windows)]
    len: u32,
    base: *const u8,
    #[cfg(unix)]
    len: usize,
    _borrow: PhantomData<&'a [u8]>,
}

impl<'a> ReadSlice<'a> {
    #[inline]
    pub fn try_new(bytes: &'a [u8]) -> Option<Self> {
        #[cfg(windows)]
        let len = u32::try_from(bytes.len()).ok()?;
        #[cfg(unix)]
        let len = bytes.len();
        Some(Self {
            #[cfg(windows)]
            len,
            base: bytes.as_ptr(),
            #[cfg(unix)]
            len,
            _borrow: PhantomData,
        })
    }

    #[inline]
    pub fn new_clamped(bytes: &'a [u8]) -> Self {
        #[cfg(windows)]
        let len = bytes.len().min(u32::MAX as usize) as u32;
        #[cfg(unix)]
        let len = bytes.len();
        Self {
            #[cfg(windows)]
            len,
            base: bytes.as_ptr(),
            #[cfg(unix)]
            len,
            _borrow: PhantomData,
        }
    }
}

/// Borrowed writable `uv_buf_t` for synchronous libuv read operations (`uv_fs_read`).
#[repr(C)]
pub struct WriteSlice<'a> {
    #[cfg(windows)]
    len: u32,
    base: *mut u8,
    #[cfg(unix)]
    len: usize,
    _borrow: PhantomData<&'a mut [u8]>,
}

impl<'a> WriteSlice<'a> {
    #[inline]
    pub fn new_clamped(bytes: &'a mut [u8]) -> Self {
        #[cfg(windows)]
        let len = bytes.len().min(u32::MAX as usize) as u32;
        #[cfg(unix)]
        let len = bytes.len();
        Self {
            #[cfg(windows)]
            len,
            base: bytes.as_mut_ptr(),
            #[cfg(unix)]
            len,
            _borrow: PhantomData,
        }
    }
}

/// Zeroed, aligned storage of a `uv_fs_t`. libuv writes addresses of its own fields into it, so it stays in
/// [`fs_call`] from the call to the cleanup.
#[repr(C, align(16))]
struct FsStorage([u8; 1024]);

/// The request for one synchronous call, which uses it up.
#[repr(transparent)]
pub struct FsCall<'r>(NonNull<FsStorage>, PhantomData<&'r mut FsStorage>);

/// The request after its call.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct FsAnswer<'r>(NonNull<FsStorage>, PhantomData<&'r FsStorage>);

struct FsRequest(FsStorage);

impl Drop for FsRequest {
    fn drop(&mut self) {
        uv_fs_req_cleanup(FsCall(NonNull::from(&mut self.0), PhantomData));
    }
}

/// Makes the synchronous call `call`, and gives what `read` takes from its status and its answer.
pub(crate) fn fs_call<T>(
    call: impl FnOnce(FsCall<'_>) -> i32,
    read: impl FnOnce(i32, FsAnswer<'_>) -> T,
) -> T {
    const UV_FS: i32 = 6;
    debug_assert!(uv_req_size(UV_FS) <= size_of::<FsStorage>());
    let mut request = FsRequest(FsStorage([0; 1024]));
    let storage = NonNull::from(&mut request.0);
    let status = call(FsCall(storage, PhantomData));
    read(status, FsAnswer(storage, PhantomData))
}

/// Length parameter for `uv_tcp_getsockname` initialized to `size_of::<SocketStorage>()`.
/// Private field prevents safe code from passing a buffer length larger than `SocketStorage`.
#[repr(transparent)]
pub(crate) struct SockLen(core::ffi::c_int);

impl SockLen {
    #[inline]
    pub(crate) const fn for_storage() -> Self {
        Self(core::mem::size_of::<SocketStorage>() as core::ffi::c_int)
    }

    #[inline]
    pub(crate) fn len(self) -> Option<usize> {
        usize::try_from(self.0)
            .ok()
            .filter(|&n| n <= core::mem::size_of::<SocketStorage>())
    }
}

/// Linear non-null owner of a `struct addrinfo` linked list returned by `uv_getaddrinfo`,
/// consumed once by `uv_freeaddrinfo` on drop.
#[repr(transparent)]
pub struct RawAddrInfo(NonNull<c_void>);

/// Platform `struct addrinfo` node borrowed from a live [`OwnedAddrInfo`] for `'a`.
#[repr(C)]
pub struct NativeAddrinfo<'a> {
    pub flags: i32,
    pub family: i32,
    pub socket_type: i32,
    pub protocol: i32,
    #[cfg(windows)]
    length: usize,
    #[cfg(not(windows))]
    length: u32,
    #[cfg(not(target_os = "linux"))]
    canonname: Option<CStrArg<'a>>,
    address: *const c_void,
    #[cfg(target_os = "linux")]
    canonname: Option<CStrArg<'a>>,
    next: Option<&'a Self>,
}

const _: () =
    assert!(core::mem::size_of::<NativeAddrinfo<'_>>() == core::mem::size_of::<AddrHintsNative>());
const _: () = assert!(
    core::mem::align_of::<NativeAddrinfo<'_>>() == core::mem::align_of::<AddrHintsNative>()
);

impl<'a> NativeAddrinfo<'a> {
    #[inline]
    pub fn canonname(&self) -> Option<&'a core::ffi::CStr> {
        self.canonname.map(CStrArg::text)
    }

    #[inline]
    pub fn addr_bytes(&self) -> Option<&'a [u8]> {
        (!self.address.is_null()).then(|| {
            // SAFETY: libuv provides a sockaddr pointer valid for `length` bytes while the
            // owning `OwnedAddrInfo` is alive (`'a`).
            unsafe { core::slice::from_raw_parts(self.address.cast::<u8>(), self.length as usize) }
        })
    }
}

/// Owned `struct addrinfo` linked list returned by synchronous or asynchronous `uv_getaddrinfo`.
pub struct OwnedAddrInfo(Option<RawAddrInfo>);

impl OwnedAddrInfo {
    #[inline]
    pub const fn from_raw_option(raw: Option<RawAddrInfo>) -> Self {
        Self(raw)
    }

    pub fn iter(&self) -> impl Iterator<Item = &NativeAddrinfo<'_>> {
        let first = self.0.as_ref().map(|raw| {
            // SAFETY: `raw` is a live `struct addrinfo` head owned by `self` until `Drop`.
            unsafe { raw.0.cast::<NativeAddrinfo<'_>>().as_ref() }
        });
        core::iter::successors(first, |node| node.next)
    }
}

impl Drop for OwnedAddrInfo {
    fn drop(&mut self) {
        if let Some(raw) = self.0.take() {
            uv_freeaddrinfo_owned(raw);
        }
    }
}

/// Where `uv_getaddrinfo_t` has its result. On Windows every request has 48 private bytes before the loop, and this one
/// three texts and a list in UTF-16 before the result.
const ADDRINFO_OFFSET: usize = if cfg!(windows) { 200 } else { 144 };

/// Zero-initialized, aligned `uv_getaddrinfo_t` storage for synchronous `uv_getaddrinfo`.
/// Private fields prevent safe code from forging `addrinfo` pointers.
#[repr(C, align(16))]
pub struct GetAddrInfoReqBuf {
    _prefix: [u8; ADDRINFO_OFFSET],
    addrinfo: Option<RawAddrInfo>,
    _tail: [u8; 104],
}

const _: () = assert!(core::mem::offset_of!(GetAddrInfoReqBuf, addrinfo) == ADDRINFO_OFFSET);
const _: () =
    assert!(core::mem::size_of::<Option<RawAddrInfo>>() == core::mem::size_of::<*mut c_void>());

impl GetAddrInfoReqBuf {
    #[inline]
    pub fn zeroed() -> Self {
        const UV_GETADDRINFO: i32 = 8;
        debug_assert!(uv_req_size(UV_GETADDRINFO) <= core::mem::size_of::<Self>());
        Self {
            _prefix: [0; ADDRINFO_OFFSET],
            addrinfo: None,
            _tail: [0; 104],
        }
    }

    #[inline]
    pub(crate) fn into_addrinfo(mut self) -> OwnedAddrInfo {
        OwnedAddrInfo::from_raw_option(self.addrinfo.take())
    }
}

impl Drop for GetAddrInfoReqBuf {
    fn drop(&mut self) {
        if let Some(raw) = self.addrinfo.take() {
            uv_freeaddrinfo_owned(raw);
        }
    }
}

/// Safe `struct addrinfo` hints block whose pointer fields are permanently null.
#[repr(C)]
pub struct AddrHintsNative {
    flags: i32,
    family: i32,
    socket_type: i32,
    protocol: i32,
    #[cfg(windows)]
    length: usize,
    #[cfg(not(windows))]
    length: u32,
    #[cfg(not(target_os = "linux"))]
    canonname: *const core::ffi::c_char,
    address: *const c_void,
    #[cfg(target_os = "linux")]
    canonname: *const core::ffi::c_char,
    next: *const Self,
}

impl AddrHintsNative {
    #[inline]
    pub const fn new(flags: i32, family: i32, socket_type: i32, protocol: i32) -> Self {
        Self {
            flags,
            family,
            socket_type,
            protocol,
            length: 0,
            canonname: core::ptr::null(),
            address: core::ptr::null(),
            next: core::ptr::null(),
        }
    }
}

/// Completed libuv request handed to its completion callback once; intentionally not `Copy`.
#[repr(transparent)]
pub struct DoneReq<'r>(NonNull<c_void>, PhantomData<&'r mut c_void>);

impl DoneReq<'_> {
    #[inline]
    const fn as_req(&self) -> Req<'_> {
        Req(self.0, PhantomData)
    }
}

pub type ReqDone<T> = fn(T, i32);
pub type DnsDone<T> = fn(T, i32, OwnedAddrInfo);

/// The callbacks an envelope may hold: only function pointers, which `on_req_done` and `on_dns_done`
/// take back. The name of a function has a type of its own without a size; an envelope with that one
/// has another layout than the one that is freed.
trait DoneFn<T> {}
impl<T> DoneFn<T> for ReqDone<T> {}
impl<T> DoneFn<T> for DnsDone<T> {}

struct ReqEnvelope<T, Cb> {
    on_done: Cb,
    data: T,
}

struct PendingReq {
    _raw: Storage,
    payload: Box<dyn Any>,
}

struct PendingReqTable {
    slots: Vec<Option<PendingReq>>,
    free: Vec<usize>,
}

impl PendingReqTable {
    const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }

    fn insert(&mut self, req: PendingReq) -> usize {
        if let Some(index) = self.free.pop() {
            self.slots[index] = Some(req);
            index + 1
        } else {
            self.slots.push(Some(req));
            self.slots.len()
        }
    }

    fn remove(&mut self, token: usize) -> Option<PendingReq> {
        let index = token.checked_sub(1)?;
        let entry = self.slots.get_mut(index)?.take()?;
        self.free.push(index);
        Some(entry)
    }
}

impl Drop for PendingReqTable {
    fn drop(&mut self) {
        // libuv may still hold pointers into in-flight requests (and their write buffers) when a
        // thread exits (e.g. `process::exit` in a repeated `preserve_exit`, or overlapped writes
        // on Windows); leak remaining slots rather than freeing live libuv requests.
        for slot in &mut self.slots {
            if let Some(pending) = slot.take() {
                core::mem::forget(pending);
            }
        }
    }
}

thread_local! {
    static PENDING_REQS: RefCell<PendingReqTable> = const { RefCell::new(PendingReqTable::new()) };
}

fn take_pending_req(token: usize) -> Option<PendingReq> {
    PENDING_REQS
        .try_with(|table| table.borrow_mut().remove(token))
        .ok()
        .flatten()
}

fn submit_envelope<K, T: 'static, Cb: DoneFn<T> + 'static>(
    kind: i32,
    data: T,
    on_done: Cb,
    call: impl FnOnce(ReadyReq<'_, K>) -> i32,
) -> Result<(), (i32, T)> {
    let raw = Storage::new(uv_req_size(kind));
    let req = raw.non_null();
    let pending = PendingReq {
        _raw: raw,
        payload: Box::new(ReqEnvelope { on_done, data }),
    };
    let token = PENDING_REQS.with(|table| table.borrow_mut().insert(pending));
    uv_req_set_data_typed(
        Req(req, PhantomData),
        core::ptr::without_provenance_mut(token),
    );
    let code = call(ReadyReq(req, PhantomData, PhantomData));
    if code != 0 {
        let pending = take_pending_req(token).expect("rejected request must still be registered");
        let env = pending
            .payload
            .downcast::<ReqEnvelope<T, Cb>>()
            .expect("request payload type matches submission");
        return Err((code, env.data));
    }
    Ok(())
}

extern "C" fn on_req_done<T: 'static>(req: DoneReq<'_>, status: i32) {
    let token = uv_req_get_data_typed(req.as_req()).addr();
    let Some(pending) = take_pending_req(token) else {
        return;
    };
    let env = pending
        .payload
        .downcast::<ReqEnvelope<T, ReqDone<T>>>()
        .expect("request payload type matches on_req_done");
    (env.on_done)(env.data, status);
}

extern "C" fn on_dns_done<T: 'static>(
    req: DoneReq<'_>,
    status: i32,
    addresses: Option<RawAddrInfo>,
) {
    let addresses = OwnedAddrInfo::from_raw_option(addresses);
    let token = uv_req_get_data_typed(req.as_req()).addr();
    let Some(pending) = take_pending_req(token) else {
        return;
    };
    let env = pending
        .payload
        .downcast::<ReqEnvelope<T, DnsDone<T>>>()
        .expect("request payload type matches on_dns_done");
    (env.on_done)(env.data, status, addresses);
}

pub(crate) fn submit_tcp_connect<T: 'static>(
    socket: Native<'_, Tcp>,
    address: &SocketStorage,
    data: T,
    on_done: ReqDone<T>,
) -> Result<(), (i32, T)> {
    submit_envelope::<ConnectReq, _, _>(UV_CONNECT, data, on_done, |ready| {
        if_open(socket, |socket| {
            uv_tcp_connect(ready, socket, address, on_req_done::<T>)
        })
    })
}

pub(crate) fn submit_pipe_connect<T: 'static>(
    pipe: Native<'_, Pipe>,
    name: CStrArg<'_>,
    data: T,
    on_done: ReqDone<T>,
) -> Result<(), (i32, T)> {
    submit_envelope::<ConnectReq, _, _>(UV_CONNECT, data, on_done, |ready| {
        if_open(pipe, |pipe| {
            uv_pipe_connect(ready, pipe, name, on_req_done::<T>);
            0
        })
    })
}

pub(crate) fn submit_getaddrinfo<T: 'static>(
    loop_: Loop<'_>,
    node: Option<CStrArg<'_>>,
    service: Option<CStrArg<'_>>,
    hints: &AddrHintsNative,
    data: T,
    on_done: DnsDone<T>,
) -> Result<(), (i32, T)> {
    submit_envelope::<GetAddrInfoReq, _, _>(UV_GETADDRINFO, data, on_done, |ready| {
        uv_getaddrinfo_async(loop_, ready, on_dns_done::<T>, node, service, hints)
    })
}

struct WritePayload<T> {
    bytes: Rc<Vec<u8>>,
    data: T,
    on_done: ReqDone<T>,
}

fn finish_write<T>(payload: WritePayload<T>, status: i32) {
    let WritePayload {
        bytes,
        data,
        on_done,
    } = payload;
    drop(bytes);
    on_done(data, status);
}

/// Submits an asynchronous `uv_write` of `&bytes[from..]`, holding `bytes` alive until completion
/// and dropping `bytes` before invoking `on_done`.
pub(crate) fn submit_write<T: 'static>(
    stream: Native<'_, Stream>,
    bytes: Rc<Vec<u8>>,
    from: usize,
    data: T,
    on_done: ReqDone<T>,
) -> Result<(), (i32, Rc<Vec<u8>>, T)> {
    let rest = &bytes[from..];
    let buf = Buffer::new(rest.as_ptr().cast_mut(), rest.len());
    let payload = WritePayload {
        bytes,
        data,
        on_done,
    };
    let on_done: ReqDone<WritePayload<T>> = finish_write::<T>;
    submit_envelope::<WriteReq, _, _>(UV_WRITE, payload, on_done, |ready| {
        // SAFETY: `payload.bytes` stays heap-pinned and immutable inside the boxed `ReqEnvelope`
        // until `finish_write` runs (or synchronous error returns it), and libuv copies `buf`
        // synchronously during `uv_write`.
        unsafe {
            uv_write_typed(
                ready,
                stream,
                &raw const buf,
                1,
                Some(on_req_done::<WritePayload<T>>),
            )
        }
    })
    .map_err(|(code, payload)| (code, payload.bytes, payload.data))
}

pub type OnClose = extern "C" fn(ClosedHandle<'_>);
pub type OnEvent<K> = extern "C" fn(Native<'_, K>);
pub type OnStatus<K> = extern "C" fn(Native<'_, K>, i32);
/// The name in the folder is not always known.
pub type OnFsEvent = extern "C" fn(Native<'_, FsEvent>, Option<CStrArg<'_>>, i32, i32);
pub type OnDone = extern "C" fn(DoneReq<'_>, i32);
pub type OnAlloc<K> = extern "C" fn(Native<'_, K>, usize, &mut ReadSpace);
pub type OnRead = extern "C" fn(Native<'_, Stream>, isize, &Buffer);
pub type OnWalk = extern "C" fn(Native<'_>, *mut c_void);

#[allow(clashing_extern_declarations, dead_code)]
#[cfg_attr(test, link(name = "uv"))]
unsafe extern "C" {
    pub fn uv_fs_closedir(
        loop_: *mut c_void,
        req: *mut c_void,
        dir: *mut c_void,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_req_get_type(req: *const c_void) -> i32;
    pub safe fn uv_try_write(
        stream: Native<'_, Stream>,
        buffer: &ReadSlice<'_>,
        count: OneBuf,
    ) -> i32;
    pub safe fn uv_tty_set_vterm_state(state: i32);
    pub safe fn uv_tty_get_vterm_state(state: &mut i32) -> i32;
    pub safe fn uv_fs_access(
        loop_: SyncNull,
        req: FsCall<'_>,
        path: CStrArg<'_>,
        mode: i32,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_copyfile(
        loop_: SyncNull,
        req: FsCall<'_>,
        from: CStrArg<'_>,
        to: CStrArg<'_>,
        flags: i32,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_fchown(
        loop_: SyncNull,
        req: FsCall<'_>,
        fd: i32,
        uid: crate::filesystem::operations::Owner,
        gid: crate::filesystem::operations::Owner,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_fstat(loop_: SyncNull, req: FsCall<'_>, fd: i32, callback: SyncNull) -> i32;
    pub safe fn uv_fs_fsync(loop_: SyncNull, req: FsCall<'_>, fd: i32, callback: SyncNull) -> i32;
    pub fn uv_fs_get_ptr(req: *const c_void) -> *mut c_void;
    pub safe fn uv_fs_get_statbuf<'r>(req: FsAnswer<'r>) -> &'r crate::filesystem::Stat;
    pub safe fn uv_fs_lstat(
        loop_: SyncNull,
        req: FsCall<'_>,
        path: CStrArg<'_>,
        callback: SyncNull,
    ) -> i32;
    safe fn uv_fs_req_cleanup(req: FsCall<'_>);
    pub safe fn uv_fs_stat(
        loop_: SyncNull,
        req: FsCall<'_>,
        path: CStrArg<'_>,
        callback: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_utime(
        loop_: SyncNull,
        req: FsCall<'_>,
        path: CStrArg<'_>,
        atime: f64,
        mtime: f64,
        callback: SyncNull,
    ) -> i32;
    pub fn uv_fileno(handle: *const c_void, fd: *mut c_void) -> i32;
    pub fn uv_pipe_init(loop_: *mut c_void, pipe: *mut c_void, ipc: i32) -> i32;
    pub fn uv_pipe_open(pipe: *mut c_void, fd: i32) -> i32;
    pub fn uv_random(
        loop_: *mut c_void,
        req: *mut c_void,
        buf: *mut c_void,
        buflen: usize,
        flags: u32,
        cb: *mut c_void,
    ) -> i32;
    pub safe fn uv_req_size(kind: i32) -> usize;
    pub fn uv_run(loop_: *mut c_void, mode: i32) -> i32;
    pub fn uv_tty_get_winsize(handle: *mut c_void, width: *mut i32, height: *mut i32) -> i32;
    pub fn uv_tty_init(loop_: *mut c_void, tty: *mut c_void, fd: i32, readable: i32) -> i32;
    pub safe fn uv_tty_reset_mode() -> i32;
    pub fn uv_tty_set_mode(tty: *mut c_void, mode: i32) -> i32;
    pub fn uv_write(
        req: *mut c_void,
        handle: *mut c_void,
        bufs: *const c_void,
        nbufs: u32,
        cb: *const c_void,
    ) -> i32;
    pub safe fn uv_cpu_info(info: &mut *mut c_void, count: &mut i32) -> i32;
    pub fn uv_free_cpu_info(info: *mut c_void, count: i32);
    safe fn uv_accept(server: Native<'_, Stream>, client: Open<'_, Stream>) -> i32;
    pub fn uv_async_init(
        loop_: *mut c_void,
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
    ) -> i32;
    pub fn uv_async_send(handle: *mut c_void) -> i32;
    pub fn uv_close(handle: *mut c_void, cb: Option<unsafe extern "C" fn(*mut c_void)>);
    #[link_name = "uv_async_init"]
    pub safe fn uv_async_init_typed(
        loop_: Loop<'_>,
        handle: Fresh<'_, Async>,
        cb: OnEvent<Async>,
    ) -> i32;
    #[link_name = "uv_async_send"]
    pub safe fn uv_async_send_typed(handle: Native<'_, Async>) -> i32;
    #[link_name = "uv_close"]
    fn uv_close_typed(handle: Open<'_>, cb: Option<OnClose>);
    #[link_name = "uv_is_closing"]
    pub safe fn uv_is_closing_typed(handle: Native<'_>) -> i32;
    #[link_name = "uv_loop_init"]
    pub safe fn uv_loop_init_typed(loop_: FreshLoop<'_>) -> i32;
    pub safe fn uv_loop_set_data(loop_: Loop<'_>, data: *mut c_void);
    #[link_name = "uv_loop_close"]
    pub fn uv_loop_close_typed(loop_: Loop<'_>) -> i32;
    #[link_name = "uv_run"]
    safe fn uv_run_typed(loop_: Loop<'_>, mode: i32) -> i32;
    #[link_name = "uv_pipe_init"]
    pub safe fn uv_pipe_init_typed(loop_: Loop<'_>, pipe: Fresh<'_, Pipe>, ipc: i32) -> i32;
    #[link_name = "uv_pipe_open"]
    safe fn uv_pipe_open_typed(pipe: Open<'_, Pipe>, fd: i32) -> i32;
    #[link_name = "uv_tty_init"]
    pub safe fn uv_tty_init_typed(
        loop_: Loop<'_>,
        tty: Fresh<'_, Tty>,
        fd: i32,
        readable: i32,
    ) -> i32;
    #[link_name = "uv_tty_set_mode"]
    pub safe fn uv_tty_set_mode_typed(tty: Native<'_, Tty>, mode: i32) -> i32;
    #[link_name = "uv_tty_get_winsize"]
    pub safe fn uv_tty_get_winsize_typed(
        tty: Native<'_, Tty>,
        width: &mut i32,
        height: &mut i32,
    ) -> i32;
    #[link_name = "uv_write"]
    pub fn uv_write_typed(
        req: ReadyReq<'_, WriteReq>,
        handle: Native<'_, Stream>,
        bufs: *const Buffer,
        nbufs: u32,
        cb: Option<OnDone>,
    ) -> i32;
    #[link_name = "uv_write"]
    pub fn uv_write_sync(
        req: *mut c_void,
        handle: Native<'_, Stream>,
        bufs: *const Buffer,
        nbufs: u32,
        cb: Option<OnDone>,
    ) -> i32;
    #[link_name = "uv_handle_set_data"]
    pub safe fn uv_handle_set_data_typed(handle: Native<'_>, data: *mut c_void);
    pub safe fn uv_handle_get_loop(handle: Native<'_>) -> *mut c_void;
    #[link_name = "uv_req_set_data"]
    pub safe fn uv_req_set_data_typed(req: Req<'_>, data: *mut c_void);
    #[link_name = "uv_req_get_data"]
    pub safe fn uv_req_get_data_typed(req: Req<'_>) -> *mut c_void;
    pub fn uv_freeaddrinfo(ai: *mut c_void);
    #[link_name = "uv_freeaddrinfo"]
    safe fn uv_freeaddrinfo_owned(ai: RawAddrInfo);
    #[link_name = "uv_fs_read"]
    pub safe fn uv_fs_read_sync(
        loop_: SyncNull,
        req: FsCall<'_>,
        file: i32,
        buf: &mut WriteSlice<'_>,
        nbufs: OneBuf,
        offset: i64,
        cb: SyncNull,
    ) -> i32;
    #[link_name = "uv_fs_write"]
    pub safe fn uv_fs_write_sync(
        loop_: SyncNull,
        req: FsCall<'_>,
        file: i32,
        buf: &ReadSlice<'_>,
        nbufs: OneBuf,
        offset: i64,
        cb: SyncNull,
    ) -> i32;
    pub fn uv_getaddrinfo(
        loop_: *mut c_void,
        req: *mut c_void,
        cb: *const c_void,
        node: *const u8,
        service: *const u8,
        hints: *const c_void,
    ) -> i32;
    #[link_name = "uv_getaddrinfo"]
    pub safe fn uv_getaddrinfo_sync(
        loop_: Loop<'_>,
        req: &mut GetAddrInfoReqBuf,
        cb: SyncNull,
        node: CStrArg<'_>,
        service: Option<CStrArg<'_>>,
        hints: &AddrHintsNative,
    ) -> i32;
    #[link_name = "uv_getaddrinfo"]
    pub safe fn uv_getaddrinfo_async(
        loop_: Loop<'_>,
        req: ReadyReq<'_, GetAddrInfoReq>,
        cb: extern "C" fn(DoneReq<'_>, i32, Option<RawAddrInfo>),
        node: Option<CStrArg<'_>>,
        service: Option<CStrArg<'_>>,
        hints: &AddrHintsNative,
    ) -> i32;
    pub safe fn uv_handle_size(kind: i32) -> usize;
    pub safe fn uv_idle_init(loop_: Loop<'_>, handle: Fresh<'_, Idle>) -> i32;
    safe fn uv_idle_start(idle: Open<'_, Idle>, cb: OnEvent<Idle>) -> i32;
    pub safe fn uv_idle_stop(idle: Native<'_, Idle>) -> i32;
    pub fn uv_is_closing(handle: *const c_void) -> i32;
    pub safe fn uv_listen(stream: Native<'_, Stream>, backlog: i32, cb: OnStatus<Stream>) -> i32;
    pub fn uv_loop_close(loop_: *mut c_void) -> i32;
    pub fn uv_loop_init(loop_: *mut c_void) -> i32;
    pub safe fn uv_loop_size() -> usize;
    pub safe fn uv_pipe_bind(handle: Native<'_, Pipe>, name: CStrArg<'_>) -> i32;
    safe fn uv_pipe_connect(
        req: ReadyReq<'_, ConnectReq>,
        handle: Open<'_, Pipe>,
        name: CStrArg<'_>,
        cb: OnDone,
    );
    pub safe fn uv_read_start(
        stream: Native<'_, Stream>,
        alloc_cb: OnAlloc<Stream>,
        read_cb: OnRead,
    ) -> i32;
    pub safe fn uv_read_stop(stream: Native<'_, Stream>) -> i32;
    pub safe fn uv_recv_buffer_size(handle: Native<'_>, value: &mut i32) -> i32;
    safe fn uv_fs_event_init(loop_: Loop<'_>, handle: Fresh<'_, FsEvent>) -> i32;
    safe fn uv_fs_event_start(
        handle: Open<'_, FsEvent>,
        cb: OnFsEvent,
        path: CStrArg<'_>,
        flags: u32,
    ) -> i32;
    pub safe fn uv_signal_init(loop_: Loop<'_>, handle: Fresh<'_, Signal>) -> i32;
    safe fn uv_signal_start(handle: Open<'_, Signal>, cb: OnStatus<Signal>, signum: i32) -> i32;
    pub safe fn uv_signal_stop(handle: Native<'_, Signal>) -> i32;
    pub safe fn uv_process_get_pid(handle: Native<'_, Process>) -> i32;
    safe fn uv_spawn(
        loop_: Loop<'_>,
        handle: Fresh<'_, Process>,
        options: &SpawnOptions<'_>,
    ) -> i32;
    pub safe fn uv_stop(loop_: Loop<'_>);
    pub safe fn uv_stream_get_write_queue_size(handle: Native<'_, Stream>) -> usize;
    #[link_name = "uv_stream_set_blocking"]
    pub safe fn uv_stream_set_blocking_typed(handle: Native<'_, Stream>, blocking: i32) -> i32;
    pub(crate) safe fn uv_tcp_bind(
        handle: Native<'_, Tcp>,
        addr: &SocketStorage,
        flags: u32,
    ) -> i32;
    safe fn uv_tcp_connect(
        req: ReadyReq<'_, ConnectReq>,
        handle: Open<'_, Tcp>,
        addr: &SocketStorage,
        cb: OnDone,
    ) -> i32;
    pub(crate) safe fn uv_tcp_getsockname(
        handle: Native<'_, Tcp>,
        name: &mut SocketStorage,
        namelen: &mut SockLen,
    ) -> i32;
    pub safe fn uv_tcp_init(loop_: Loop<'_>, handle: Fresh<'_, Tcp>) -> i32;
    pub safe fn uv_tcp_nodelay(handle: Native<'_, Tcp>, enable: i32) -> i32;
    pub safe fn uv_timer_init(loop_: Loop<'_>, handle: Fresh<'_, Timer>) -> i32;
    pub safe fn uv_timer_start(
        handle: Native<'_, Timer>,
        cb: OnEvent<Timer>,
        timeout: u64,
        repeat: u64,
    ) -> i32;
    pub safe fn uv_timer_stop(handle: Native<'_, Timer>) -> i32;
    pub safe fn uv_unref(handle: Native<'_>);
    pub safe fn uv_walk(loop_: Loop<'_>, cb: OnWalk, arg: *mut c_void);
    safe fn uv_loop_alive(loop_: Loop<'_>) -> i32;
    pub safe fn uv_fs_open(
        l: SyncNull,
        req: FsCall<'_>,
        path: CStrArg<'_>,
        flags: i32,
        mode: i32,
        cb: SyncNull,
    ) -> i32;
    pub safe fn uv_fs_close(l: SyncNull, req: FsCall<'_>, fd: i32, cb: SyncNull) -> i32;

    // Clock and diagnostics helpers used by `logging` and `matches`.
    pub fn uv_print_all_handles(loop_: *mut c_void, stream: *mut c_void);
    #[link_name = "uv_print_all_handles"]
    pub safe fn uv_print_all_handles_typed(
        loop_: Loop<'_>,
        stream: reovim_base::libc_ext::FileStream<'_>,
    );
    pub safe fn uv_now(loop_state: Loop<'_>) -> u64;
    pub safe fn uv_timer_get_due_in(timer: Native<'_, Timer>) -> u64;
    pub safe fn uv_handle_get_data(handle: Native<'_>) -> *mut c_void;
    #[cfg(windows)]
    pub fn uv_thread_create(
        thread: *mut *mut c_void,
        run: unsafe extern "C" fn(*mut c_void),
        arg: *mut c_void,
    ) -> i32;
    #[cfg(windows)]
    pub fn uv_thread_detach(thread: *mut *mut c_void) -> i32;

    pub safe fn uv_interface_addresses(addresses: &mut *mut c_void, count: &mut i32) -> i32;
    pub fn uv_free_interface_addresses(addresses: *mut c_void, count: i32);

    pub fn uv_fs_get_type(req: *const c_void) -> i32;
    pub safe fn uv_fs_get_result(req: FsAnswer<'_>) -> isize;
    pub fn uv_queue_work(
        loop_: *mut c_void,
        request: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
        after: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub fn uv_handle_set_data(handle: *mut c_void, data: *mut c_void);
    pub fn uv_handle_get_type(handle: *const c_void) -> i32;
    pub fn uv_req_set_data(req: *mut c_void, data: *mut c_void);
    pub fn uv_req_get_data(req: *const c_void) -> *mut c_void;

    // f1 luv->Rust: timer/idle/check/prepare/tcp/udp/dns/poll/loop/metrics/sem/misc
    pub safe fn uv_update_time(loop_: Loop<'_>);
    pub safe fn uv_backend_fd(loop_: Loop<'_>) -> i32;
    pub safe fn uv_backend_timeout(loop_: Loop<'_>) -> i32;
    pub fn uv_print_active_handles(loop_: *mut c_void, stream: *mut c_void);
    pub fn uv_loop_configure(loop_: *mut c_void, option: i32, ...) -> i32;
    pub fn uv_metrics_info(loop_: *mut c_void, metrics: *mut c_void) -> i32;
}

pub use crate::runtime_rs::uv::native::{dl::*, error::*, ip::*, os::*};
