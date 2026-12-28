//! Lua userdata and callback references for libuv handles.
//!
//! A handle is one allocation, counted by `Arc`: one count is held by the handle itself until
//! libuv is done with it (`held`), and each method call or callback takes one more. So the data
//! outlives a callback that closes the handle and runs the loop again.

use super::native::{self as uv, Fresh, Handle, Kind, Loop, Native, OnEvent, Open, Stream, Text};
use super::{
    CallbackSlot, Ctx, HandleKind, LuaRef, LuvCtx, LuvStack, NOREF, OwnedUvStorage, REFNIL,
    RawHandle, SafeMethod,
};
use core::{
    ffi::CStr,
    marker::PhantomData,
    ops::Deref,
    ptr::{self, NonNull},
    sync::atomic::{AtomicI32, AtomicPtr, Ordering::Relaxed},
};

use super::REGISTRY;
use super::posix as libc;
use super::req;
use super::request::{Ready, Submitted};
use super::thread_arg::ThreadArg;
use crate::event::loop_state::TurnsAreSeen;
use crate::runtime_rs::uv::luv_stream::Buffer;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

/// Process-wide table of live handles keyed by their `uv_handle_t` address.
/// Holds libuv's `Arc` count from `setup` until `HandleData::free`, so `HandleData::of` and
/// `slot` resolve handles safely across threads (`uv_async`) without `Arc::from_raw`.
static LIVE_HANDLES: OnceLock<RwLock<BTreeMap<usize, Arc<HandleData>>>> = OnceLock::new();

fn live_handles() -> &'static RwLock<BTreeMap<usize, Arc<HandleData>>> {
    LIVE_HANDLES.get_or_init(|| RwLock::new(BTreeMap::new()))
}

/// Typed per-handle auxiliary state.
pub(super) enum HandleExtra {
    None,
    AsyncArgs(Mutex<Vec<ThreadArg>>),
    UdpMmsgs(usize),
    /// Of a check or prepare handle; empty after it is closed.
    SeesTurns(RwLock<Option<TurnsAreSeen>>),
}

/// The state of a handle. The worker thread that sends to a `uv_async` handle reads it too, so
/// the fields that change are atomics.
pub(super) struct HandleData {
    reference: AtomicI32,
    callbacks: [AtomicI32; 2],
    ctx: AtomicPtr<LuvCtx<'static>>,
    pub(super) extra: HandleExtra,
    // Lua can invoke __gc while the registry still owns the userdata.
    rooted_userdata: LuaRef,
    own: Allocated,
    /// The handle that has the requests made after close(). `None` in the cell: the close callback
    /// ran, and none is made any more.
    stand_in: OnceLock<Option<Allocated>>,
    /// The datagrams that libuv takes after close() and never sends.
    unsent: RwLock<Vec<Unsent>>,
    /// Reusable read/recv buffer owned by this handle (eliminates per-read libc malloc/free).
    read_buf: RwLock<Vec<u8>>,
}

struct Unsent {
    /// The root of the request.
    req: LuaRef,
    status: i32,
    size: usize,
}

/// The storage of an initialized handle, of the type of the `Live` that made it.
struct Allocated {
    /// The start of `_storage`.
    raw: AtomicPtr<core::ffi::c_void>,
    _storage: OwnedUvStorage,
}

impl From<OwnedUvStorage> for Allocated {
    fn from(mut storage: OwnedUvStorage) -> Self {
        Self {
            raw: AtomicPtr::new(storage.as_non_null().as_ptr()),
            _storage: storage,
        }
    }
}

/// A handle of type `K` whose storage lives as long as this value.
pub(super) struct Live<K = Handle>(Arc<HandleData>, PhantomData<fn(K)>);

impl<K> Deref for Live<K> {
    type Target = HandleData;

    fn deref(&self) -> &HandleData {
        &self.0
    }
}

impl<K> Live<K> {
    pub(super) fn native(&self) -> Native<'_, K> {
        self.in_storage(&self.own)
    }

    fn in_storage<'a>(&'a self, handle: &'a Allocated) -> Native<'a, K> {
        let raw = NonNull::new(handle.raw.load(Relaxed)).expect("a handle has storage");
        // SAFETY: only `setup` and `narrow` make a `Live<K>`, for an initialized `K` handle, and
        // `submit` initializes its stand-in as one; the borrowed `Arc` owns the storage of both.
        unsafe { Native::from_raw(raw) }
    }

    fn stand_in(&self) -> Option<Native<'_, K>> {
        let stand_in = self.stand_in.get()?.as_ref()?;
        Some(self.in_storage(stand_in))
    }

    /// The handle that has the requests: this one, unless it got some after close().
    pub(super) fn target(&self) -> Native<'_, K> {
        self.stand_in().unwrap_or_else(|| self.native())
    }

    /// The same handle under another type, which the caller has compared with libuv's.
    fn narrow<T>(self) -> Live<T> {
        Live(self.0, PhantomData)
    }
}

/// A type of handle on which a request can be made after close().
pub(super) trait Submits: Checked {
    fn init(loop_: Loop, handle: Fresh<'_, Self>) -> i32;
}

impl Submits for uv::Pipe {
    fn init(loop_: Loop, handle: Fresh<'_, Self>) -> i32 {
        uv::uv_pipe_init(loop_, handle, 0)
    }
}

impl Submits for uv::Tcp {
    fn init(loop_: Loop, handle: Fresh<'_, Self>) -> i32 {
        uv::uv_tcp_init(loop_, handle)
    }
}

impl Submits for uv::Udp {
    fn init(loop_: Loop, handle: Fresh<'_, Self>) -> i32 {
        uv::uv_udp_init_ex(loop_, handle, 0)
    }
}

impl<K: Submits> Live<K> {
    /// The status of `op`, which gives the request `r` to libuv.
    ///
    /// libuv opens a closing handle again for that, runs the request until the handle is closed,
    /// and then frees a handle that the loop still uses. So a second handle runs it. It is closed
    /// when this one is, before the close callback.
    pub(super) fn submit<'r>(
        &self,
        r: Ready<'r>,
        op: impl FnOnce(Ready<'r>, Open<'_, K>) -> Submitted<'r>,
    ) -> Submitted<'r> {
        match self.for_request() {
            Some(handle) => op(r, handle),
            None => r.refuse(-libc::ECANCELED),
        }
    }

    /// The handle that can take a request now: this one, or its stand-in after close().
    pub(super) fn for_request(&self) -> Option<Open<'_, K>> {
        self.native().open().or_else(|| {
            self.stand_in.get_or_init(|| self.new_stand_in());
            self.stand_in().and_then(Native::open)
        })
    }

    /// Takes the request of a datagram that ends with `status` when this handle is closed.
    pub(super) fn end_unsent(&self, data: &req::ReqData, status: i32, size: usize) -> i32 {
        if matches!(self.stand_in.get(), Some(None)) {
            return -libc::ECANCELED;
        }
        let req = data.req_ref;
        let mut unsent = self.unsent.write().unwrap_or_else(PoisonError::into_inner);
        unsent.push(Unsent { req, status, size });
        0
    }

    /// The number of datagrams that wait, and of their bytes.
    pub(super) fn unsent(&self) -> (usize, usize) {
        let unsent = self.unsent.read().unwrap_or_else(PoisonError::into_inner);
        (
            unsent.len(),
            unsent.iter().map(|datagram| datagram.size).sum(),
        )
    }

    fn new_stand_in(&self) -> Option<Allocated> {
        let size = crate::ffi::libuv::uv_handle_size(K::KIND as i32);
        let mut storage = OwnedUvStorage::new_zeroed(size);
        if K::init(self.ctx().loop_?, Fresh::new(&mut storage)) < 0 {
            return None;
        }
        let made = Allocated::from(storage);
        uv::uv_handle_set_data(self.in_storage(&made).any(), self.address());
        live_handles()
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(made.raw.load(Relaxed).addr(), Arc::clone(&self.0));
        Some(made)
    }
}

/// Whether `handle` only has the requests of a closing handle, whose close callback closes it.
pub(super) fn is_stand_in(handle: Native<'_>) -> bool {
    HandleData::of(handle).is_some_and(|data| data.native().as_ptr() != handle.as_ptr())
}

impl HandleKind {
    pub(super) fn metatable(self) -> &'static CStr {
        match self {
            Self::Async => c"uv_async",
            Self::Check => c"uv_check",
            Self::FsEvent => c"uv_fs_event",
            Self::FsPoll => c"uv_fs_poll",
            Self::Handle => c"uv_handle",
            Self::Idle => c"uv_idle",
            Self::Pipe => c"uv_pipe",
            Self::Poll => c"uv_poll",
            Self::Prepare => c"uv_prepare",
            Self::Process => c"uv_process",
            Self::Stream => c"uv_stream",
            Self::Tcp => c"uv_tcp",
            Self::Timer => c"uv_timer",
            Self::Tty => c"uv_tty",
            Self::Udp => c"uv_udp",
            Self::Signal => c"uv_signal",
        }
    }

    pub(super) fn is_abstract(self) -> bool {
        matches!(self, Self::Handle | Self::Stream)
    }
}

/// Normalize a relative Lua stack index to an absolute positive index.
pub(super) fn resolve_stack_index(top: i32, index: i32) -> i32 {
    if index < 0 { top + index + 1 } else { index }
}

/// Whether a `send_buffer_size`/`recv_buffer_size` argument requests a query (`0`) vs mutation.
pub(super) fn is_buffer_size_query(value: i32) -> bool {
    value == 0
}

/// Push the userdata of a new `K` handle and return the handle's storage.
#[inline(never)]
fn alloc<K: Kind>(s: LuvStack) -> OwnedUvStorage {
    let mut storage = OwnedUvStorage::new_zeroed(crate::ffi::libuv::uv_handle_size(K::KIND as i32));
    s.inner()
        .push_copy_userdata::<RawHandle>(storage.as_non_null().as_ptr());
    storage
}

/// Register the initialized handle in `storage`, whose userdata is on the top of the stack.
#[inline(never)]
fn setup<K: Kind>(s: LuvStack, ctx: Ctx, storage: OwnedUvStorage, extra: HandleExtra) -> Live<K> {
    s.get_registry_field(K::KIND.metatable());
    s.set_metatable(-2);
    s.push_value(-1);
    let reference = s.ref_registry();
    let data = Arc::new(HandleData {
        reference: AtomicI32::new(reference),
        callbacks: [const { AtomicI32::new(NOREF) }; 2],
        ctx: AtomicPtr::new(ctx.0),
        extra,
        rooted_userdata: reference,
        own: storage.into(),
        stand_in: OnceLock::new(),
        unsent: RwLock::default(),
        read_buf: RwLock::default(),
    });
    let live = Live::<K>(Arc::clone(&data), PhantomData);
    uv::uv_handle_set_data(live.native().any(), live.address());
    live_handles()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(live.own.raw.load(Relaxed).addr(), data);
    s.get_registry_field(c"LUV_HANDLES");
    s.inner().push_lightuserdata(live.address());
    s.push_bool(true);
    s.raw_set(-3);
    s.pop(1);
    live
}

impl HandleData {
    /// The data of a handle that `setup` registered; none before that.
    pub(super) fn of<K>(handle: Native<'_, K>) -> Option<Live<K>> {
        let addr = handle.as_ptr().addr();
        let data = live_handles()
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&addr)
            .cloned()?;
        Some(Live(data, PhantomData))
    }

    /// Gives libuv's `on_alloc` callback a slice of this handle's reusable read buffer.
    pub(super) fn allocate_read_buf(&self, size: usize, buffer: &mut Buffer) {
        if size == 0 {
            *buffer = Buffer::new(ptr::null_mut(), 0);
            return;
        }
        let mut buf = self
            .read_buf
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if buf.len() < size {
            buf.resize(size, 0);
        }
        *buffer = Buffer::new(buf.as_mut_ptr(), size);
    }

    /// Borrows the filled slice inside this handle's read buffer (supporting `UDP_MMSG_CHUNK`
    /// sub-slices at an offset inside the shared buffer). Drops the lock before returning.
    pub(super) fn with_read_slice(
        &self,
        buffer: Option<&Buffer>,
        len: usize,
        f: impl FnOnce(&[u8]),
    ) {
        let Some(buffer) = buffer.filter(|b| !b.base.is_null() && len > 0) else {
            f(&[]);
            return;
        };
        let buf = self.read_buf.read().unwrap_or_else(PoisonError::into_inner);
        let slice = buffer
            .base
            .addr()
            .checked_sub(buf.as_ptr().addr())
            .and_then(|offset| offset.checked_add(len).map(|end| (offset, end)))
            .and_then(|(offset, end)| buf.get(offset..end))
            .unwrap_or(&[]);
        f(slice);
    }

    /// The value of libuv's data slot, and the key in `LUV_HANDLES`.
    fn address(&self) -> *mut core::ffi::c_void {
        ptr::from_ref(self).cast_mut().cast()
    }

    fn ctx(&self) -> LuvCtx<'static> {
        Ctx(self.ctx.load(Relaxed)).get()
    }

    /// The Lua state that runs the callbacks of this handle.
    pub(super) fn stack(&self) -> LuvStack<'static> {
        self.ctx().state
    }

    /// Call the Lua callback in `slot` with the `nargs` values on the top of the stack.
    #[inline(never)]
    pub(super) fn call_callback(&self, slot: CallbackSlot, nargs: i32) {
        let ctx = self.ctx();
        let s = ctx.state;
        let reference = self.callbacks[slot as usize].load(Relaxed);
        if reference == NOREF {
            s.set_top(-nargs - 1);
        } else {
            s.raw_geti(REGISTRY, reference);
            if nargs > 0 {
                s.inner().insert(-1 - nargs);
            }
            ctx.call_event(nargs);
        }
    }

    pub(super) fn push_handle(&self, s: LuvStack) {
        s.raw_geti(REGISTRY, self.reference.load(Relaxed));
    }

    fn unref(&self, s: LuvStack) {
        for reference in [&self.reference, &self.callbacks[0], &self.callbacks[1]] {
            s.inner()
                .unref_registry(REGISTRY, reference.swap(NOREF, Relaxed));
        }
    }

    /// Forget a handle that libuv no longer uses. Its storage goes with the last count.
    fn free(&self) {
        let s = self.stack();
        if self.reference.load(Relaxed) == REFNIL {
            // Early __gc leaves the userdata rooted, so methods can still close it.
            // Clear the slot as its native allocation is actually being freed.
            s.raw_geti(REGISTRY, self.rooted_userdata);
            let raw = self.own.raw.load(Relaxed);
            if s.type_at(-1) == 7 && s.inner().read_copy_userdata::<RawHandle>(-1) == Some(raw) {
                clear_slot(s, -1);
            }
            s.pop(1);
        }
        s.get_registry_field(c"LUV_HANDLES");
        s.inner().push_lightuserdata(self.address());
        s.push_nil();
        s.raw_set(-3);
        s.pop(1);
        let own_addr = self.own.raw.load(Relaxed).addr();
        let stand_in_addr = self
            .stand_in
            .get()
            .and_then(Option::as_ref)
            .map(|s| s.raw.load(Relaxed).addr());
        let removed = {
            let mut live = live_handles()
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            (
                live.remove(&own_addr),
                stand_in_addr.and_then(|addr| live.remove(&addr)),
            )
        };
        drop(removed);
    }
}

/// Make the userdata at `index` one of no handle.
fn clear_slot(s: LuvStack, index: i32) {
    s.inner()
        .write_copy_userdata::<RawHandle>(index, ptr::null_mut());
}

/// The handle in the pointer-sized userdata at `index`.
fn slot(s: LuvStack, index: i32) -> Option<Live> {
    let raw = s.inner().read_copy_userdata::<RawHandle>(index)?;
    if raw.is_null() {
        return None;
    }
    let data = live_handles()
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&raw.addr())
        .cloned()?;
    Some(Live(data, PhantomData))
}

#[inline(never)]
pub(super) fn check_member(s: LuvStack, index: i32, registry: &CStr, message: &CStr) -> Live {
    let top = s.get_top();
    let absolute = resolve_stack_index(top, index);
    if s.type_at(absolute) == 7 && s.obj_len(absolute) == size_of::<RawHandle>() {
        s.get_registry_field(registry);
        if s.inner().get_metatable(absolute) {
            s.raw_get(-2);
            if s.to_bool(-1) {
                s.set_top(top);
                if let Some(handle) = slot(s, absolute) {
                    return handle;
                }
            }
        }
        s.set_top(top);
    }
    s.arg_error(index, message);
}

/// A type of handle that an argument can be checked for.
pub(super) trait Checked: Kind + Sized {
    #[inline(never)]
    fn check(s: LuvStack, index: i32) -> Live<Self> {
        let name = Self::KIND.metatable();
        let _ = s.inner().check_udata(index, name);
        if let Some(handle) = slot(s, index)
            && uv::uv_handle_get_type(handle.native()) == Self::KIND as i32
        {
            return handle.narrow();
        }
        let msg = std::ffi::CString::new(format!("Expected {}_t", name.to_string_lossy()))
            .unwrap_or_else(|_| std::ffi::CString::new("Expected uv handle").unwrap());
        s.arg_error(index, &msg);
    }
}

impl Checked for Handle {
    fn check(s: LuvStack, index: i32) -> Live {
        check_member(s, index, c"uv_handle", c"Expected uv_handle userdata")
    }
}

impl Checked for Stream {
    fn check(s: LuvStack, index: i32) -> Live<Stream> {
        // Only pipes, TCP sockets and terminals are members of this class.
        check_member(s, index, c"uv_stream", c"Expected uv_stream userdata").narrow()
    }
}

macro_rules! concrete {
    ($($name:ident)*) => {$(impl Checked for uv::$name {})*};
}
concrete!(Async Check FsEvent FsPoll Idle Pipe Poll Prepare Process Tcp Timer Tty Udp Signal);

/// Check that argument `index` is a live handle of type `K`.
pub(super) fn check<K: Checked>(s: LuvStack, index: i32) -> Live<K> {
    K::check(s, index)
}

#[inline(never)]
pub(super) fn set_callback(s: LuvStack, data: &HandleData, slot: CallbackSlot, index: i32) {
    s.check_callable(index);
    let callback = &data.callbacks[slot as usize];
    s.inner().unref_registry(REGISTRY, callback.load(Relaxed));
    s.push_value(index);
    callback.store(s.ref_registry(), Relaxed);
}

pub(super) extern "C-unwind" fn close_cb(handle: Native<'_>) {
    let Some(data) = HandleData::of(handle) else {
        return;
    };
    if !data.requests_ended(handle, close_cb) {
        return;
    }
    if let HandleExtra::SeesTurns(turns) = &data.extra {
        turns.write().unwrap_or_else(PoisonError::into_inner).take();
    }
    if data.reference.load(Relaxed) > 0 {
        data.call_callback(CallbackSlot::Close, 0);
        data.unref(data.stack());
    } else {
        data.free();
    }
}

extern "C-unwind" fn free_cb(handle: Native<'_>) {
    if let Some(data) = HandleData::of(handle)
        && data.requests_ended(handle, free_cb)
    {
        data.free();
    }
}

impl Live {
    /// Ends the requests that the closed `handle` leaves. False when a stand-in has some: `on_close`
    /// runs again for that one.
    fn requests_ended(&self, handle: Native<'_>, on_close: uv::OnClose) -> bool {
        if !is_stand_in(handle)
            && let Some(stand_in) = self.stand_in.get_or_init(|| None)
        {
            return !close_native(self.in_storage(stand_in), on_close);
        }
        let unsent = {
            let mut unsent = self.unsent.write().unwrap_or_else(PoisonError::into_inner);
            core::mem::take(&mut *unsent)
        };
        let s = self.stack();
        for datagram in unsent {
            s.raw_geti(REGISTRY, datagram.req);
            let data = req::check(s, s.get_top());
            super::stream::end(&data, datagram.status);
            s.pop(1);
        }
        true
    }
}

/// Close `handle`; false when it is already closing.
pub(super) fn close_native(handle: Native<'_>, on_close: uv::OnClose) -> bool {
    let Some(handle) = handle.open() else {
        return false;
    };
    // SAFETY: the handle is not closing, and is freed by nothing but the close callback.
    unsafe { uv::uv_close(handle, on_close) };
    true
}

fn gc(s: LuvStack) -> i32 {
    if s.type_at(1) != 7
        || s.inner()
            .read_copy_userdata::<RawHandle>(1)
            .is_none_or(|raw| raw.is_null())
    {
        return 0;
    }
    let handle = check::<Handle>(s, 1);
    if handle.reference.load(Relaxed) == NOREF {
        clear_slot(s, 1);
        if !close_native(handle.native(), free_cb) {
            handle.free();
        }
    } else {
        handle.reference.store(REFNIL, Relaxed);
    }
    0
}

fn kind_of(s: LuvStack) -> (RawHandle, i32) {
    let handle = check::<Handle>(s, 1);
    let native = handle.native();
    (native.as_ptr(), uv::uv_handle_get_type(native))
}

fn tostring(s: LuvStack) -> i32 {
    let (h, kind) = kind_of(s);
    let name = HandleKind::name_from_raw(kind)
        .map(|c| c.to_string_lossy())
        .unwrap_or_else(|| std::borrow::Cow::Borrowed("handle"));
    let formatted = format!("uv_{name}_t: {h:p}");
    s.push_bytes(formatted.as_bytes());
    1
}

fn close(s: LuvStack) -> i32 {
    let has_cb = s.type_at(2) > 0;
    let handle = check::<Handle>(s, 1);
    if uv::uv_is_closing(handle.native()) != 0 {
        s.raise_error(format!(
            "handle {:p} is already closing",
            handle.native().as_ptr()
        ));
    }
    if has_cb {
        set_callback(s, &handle, CallbackSlot::Close, 2);
    }
    close_native(handle.native(), close_cb);
    0
}

fn handle_predicate(s: LuvStack, query: extern "C-unwind" fn(Native<'_>) -> i32) -> i32 {
    let status = call(s, query);
    if status < 0 {
        return s.push_error(status);
    }
    s.push_bool(status != 0);
    1
}

fn is_active(s: LuvStack) -> i32 {
    handle_predicate(s, uv::uv_is_active)
}

fn is_closing(s: LuvStack) -> i32 {
    handle_predicate(s, uv::uv_is_closing)
}

fn has_ref(s: LuvStack) -> i32 {
    handle_predicate(s, uv::uv_has_ref)
}

fn add_ref(s: LuvStack) -> i32 {
    call(s, uv::uv_ref);
    0
}

fn unref(s: LuvStack) -> i32 {
    call(s, uv::uv_unref);
    0
}

fn buffer_size(s: LuvStack, op: extern "C-unwind" fn(Native<'_>, &mut i32) -> i32) -> i32 {
    let handle = check::<Handle>(s, 1);
    let mut value = if s.type_at(2) > 0 {
        s.check_integer(2) as i32
    } else {
        0
    };
    let querying = is_buffer_size_query(value);
    let status = op(handle.native(), &mut value);
    if status >= 0 && querying {
        s.push_integer(value as isize);
        1
    } else {
        s.push_result(status)
    }
}

fn send_buffer_size(s: LuvStack) -> i32 {
    buffer_size(s, uv::uv_send_buffer_size)
}

fn recv_buffer_size(s: LuvStack) -> i32 {
    buffer_size(s, uv::uv_recv_buffer_size)
}

/// The descriptor of `handle`, or libuv's error.
pub(super) fn descriptor(handle: Native<'_>) -> Result<isize, i32> {
    let mut fd = Default::default();
    match uv::uv_fileno(handle, &mut fd) {
        status if status < 0 => Err(status),
        _ => Ok(fd as isize),
    }
}

fn fileno(s: LuvStack) -> i32 {
    match descriptor(check::<Handle>(s, 1).native()) {
        Ok(fd) => {
            s.push_integer(fd);
            1
        }
        Err(status) => s.push_error(status),
    }
}

fn get_type(s: LuvStack) -> i32 {
    let (_h, kind) = kind_of(s);
    let name = HandleKind::name_from_raw(kind).unwrap_or(c"");
    s.push_cstr(name);
    s.push_integer(kind as isize);
    2
}

pub(super) const METHODS: &[SafeMethod] = &[
    (c"is_active", is_active),
    (c"is_closing", is_closing),
    (c"close", close),
    (c"ref", add_ref),
    (c"unref", unref),
    (c"has_ref", has_ref),
    (c"send_buffer_size", send_buffer_size),
    (c"recv_buffer_size", recv_buffer_size),
    (c"fileno", fileno),
];
pub(super) const MODULE_FUNCTIONS: &[SafeMethod] = &[(c"handle_get_type", get_type)];

pub(super) fn register_metatable(s: LuvStack, kind: HandleKind, methods: &[SafeMethod]) {
    s.get_registry_field(c"uv_handle");
    if kind.is_abstract() {
        // luv replaces these abstract metatables' registry names with membership tables.
        // The original metatables survive only as keys in the handle set.
        s.create_table(0, 3);
    } else {
        s.new_metatable(kind.metatable());
    }
    s.register_safe_functions(&[(c"__tostring", tostring), (c"__gc", gc)]);
    s.create_table(0, (methods.len() + METHODS.len() + 1) as i32);
    s.register_safe_functions(methods);
    s.register_safe_functions(METHODS);
    s.register_safe_functions(&[(c"get_type", get_type)]);
    s.set_field(-2, c"__index");
    s.push_bool(true);
    s.raw_set(-3);
    s.set_top(-2);
}

/// Shared libuv callback for 0-argument event handles (`idle`, `check`, `prepare`, `timer`).
pub(super) extern "C-unwind" fn simple_event_cb<K>(handle: Native<'_, K>) {
    if let Some(data) = HandleData::of(handle) {
        data.call_callback(CallbackSlot::Event, 0);
    }
}

/// Create a `K` handle: its userdata is on the top of the stack, unless `init` fails.
pub(super) fn create<K: Kind>(
    s: LuvStack,
    extra: HandleExtra,
    init: impl FnOnce(Loop, Fresh<'_, K>) -> i32,
) -> Result<Live<K>, i32> {
    let ctx = super::context(s);
    let loop_ = ctx.get().open_loop(s);
    let mut storage = alloc::<K>(s);
    let status = init(loop_, Fresh::new(&mut storage));
    if status < 0 {
        s.pop(1);
        return Err(status);
    }
    Ok(setup(s, ctx, storage, extra))
}

/// Create a process handle for `uv_spawn`, which initializes the rest of it.
pub(super) fn new_process(s: LuvStack) -> Live<uv::Process> {
    let mut storage = alloc::<uv::Process>(s);
    storage.write_i32_at(
        crate::runtime_rs::uv::luv_process::HANDLE_TYPE_OFFSET,
        crate::runtime_rs::uv::luv_process::UV_PROCESS_KIND,
    );
    setup(s, super::context(s), storage, HandleExtra::None)
}

/// The results of a function that made a handle.
pub(super) fn created<K>(s: LuvStack, handle: Result<Live<K>, i32>) -> i32 {
    match handle {
        Ok(_) => 1,
        Err(status) => s.push_error(status),
    }
}

/// `create` for a handle without state of its own.
pub(super) fn new<K: Kind>(
    s: LuvStack,
    init: extern "C-unwind" fn(Loop, Fresh<'_, K>) -> i32,
) -> i32 {
    new_with(s, |loop_, handle| init(loop_, handle))
}

/// `new` for an `init` that takes more values.
pub(super) fn new_with<K: Kind>(s: LuvStack, init: impl FnOnce(Loop, Fresh<'_, K>) -> i32) -> i32 {
    created(s, create(s, HandleExtra::None, init))
}

/// `new` for a handle whose callback runs at every turn of the loop.
pub(super) fn new_turn<K: Kind>(
    s: LuvStack,
    init: extern "C-unwind" fn(Loop, Fresh<'_, K>) -> i32,
) -> i32 {
    let extra = HandleExtra::SeesTurns(RwLock::new(Some(TurnsAreSeen::begin())));
    created(s, create(s, extra, |loop_, handle| init(loop_, handle)))
}

/// Start a simple 0-argument event handle (`idle`, `check`, `prepare`).
pub(super) fn start_simple<K: Checked>(
    s: LuvStack,
    start: extern "C-unwind" fn(Open<'_, K>, OnEvent<K>) -> i32,
) -> i32 {
    let handle = check::<K>(s, 1);
    set_callback(s, &handle, CallbackSlot::Event, 2);
    s.push_result(
        handle
            .native()
            .if_open(|handle| start(handle, simple_event_cb)),
    )
}

/// The value of `op` for the handle that is argument 1.
pub(super) fn call<K: Checked, R>(s: LuvStack, op: extern "C-unwind" fn(Native<'_, K>) -> R) -> R {
    op(check::<K>(s, 1).native())
}

/// Push the status of `op` for the handle that is argument 1.
pub(super) fn run<K: Checked>(s: LuvStack, op: extern "C-unwind" fn(Native<'_, K>) -> i32) -> i32 {
    s.push_result(call(s, op))
}

/// `run` for an `op` that a closing handle does not get.
pub(super) fn run_open<K: Checked>(
    s: LuvStack,
    op: extern "C-unwind" fn(Open<'_, K>) -> i32,
) -> i32 {
    s.push_result(check::<K>(s, 1).native().if_open(|handle| op(handle)))
}

/// `run_open` with more values.
pub(super) fn run_open_with<K: Checked, A>(
    s: LuvStack,
    args: impl FnOnce(LuvStack) -> A,
    op: impl FnOnce(Open<'_, K>, A) -> i32,
) -> i32 {
    let handle = check::<K>(s, 1);
    let args = args(s);
    s.push_result(handle.native().if_open(|handle| op(handle, args)))
}

/// `call` with one more value. The handle is checked before the value is read, as in luv.
pub(super) fn call_arg<K: Checked, A, R>(
    s: LuvStack,
    arg: impl FnOnce(LuvStack) -> A,
    op: extern "C-unwind" fn(Native<'_, K>, A) -> R,
) -> R {
    let handle = check::<K>(s, 1);
    op(handle.native(), arg(s))
}

/// `run` with one more value.
pub(super) fn run_arg<K: Checked, A>(
    s: LuvStack,
    arg: impl FnOnce(LuvStack) -> A,
    op: extern "C-unwind" fn(Native<'_, K>, A) -> i32,
) -> i32 {
    s.push_result(call_arg(s, arg, op))
}

/// `run` with two more values.
pub(super) fn run_arg2<K: Checked, A, B>(
    s: LuvStack,
    args: impl FnOnce(LuvStack) -> (A, B),
    op: extern "C-unwind" fn(Native<'_, K>, A, B) -> i32,
) -> i32 {
    let handle = check::<K>(s, 1);
    let (a, b) = args(s);
    s.push_result(op(handle.native(), a, b))
}

/// Push an integer that `op` reads from the handle that is argument 1.
pub(super) fn integer<K: Checked, R>(
    s: LuvStack,
    op: extern "C-unwind" fn(Native<'_, K>) -> R,
    to_isize: fn(R) -> isize,
) -> i32 {
    s.push_integer(to_isize(call(s, op)));
    1
}

/// Push what waits to be sent, as `op` counts it.
pub(super) fn queue_length<K: Checked>(
    s: LuvStack,
    op: extern "C-unwind" fn(Native<'_, K>) -> usize,
) -> i32 {
    s.push_integer(op(check::<K>(s, 1).target()) as isize);
    1
}

/// Start a path watcher (`fs_event`, `fs_poll`): the path is argument 2, the callback argument 4.
pub(super) fn start_path_watcher<K: Checked, C>(
    s: LuvStack,
    callback: C,
    arg: impl FnOnce(LuvStack) -> u32,
    start: for<'h, 't> extern "C-unwind" fn(Open<'h, K>, C, Text<'t>, u32) -> i32,
) -> i32 {
    let handle = check::<K>(s, 1);
    let path = s.check_cstr(2);
    let arg = arg(s);
    set_callback(s, &handle, CallbackSlot::Event, 4);
    let start = |handle| start(handle, callback, path.into(), arg);
    s.push_result(handle.native().if_open(start))
}

/// Push the path that `op` gives for the handle that is argument 1.
pub(super) fn push_path<K: Checked>(s: LuvStack, op: uv::PathOf<K>) -> i32 {
    let mut path = [0u8; crate::runtime_rs::uv::luv_watch::PATH_CAPACITY];
    let handle = check::<K>(s, 1);
    match uv::path_of(handle.native(), op, &mut path) {
        Ok(path) => {
            s.push_bytes(path);
            1
        }
        Err(status) => s.push_error(status),
    }
}

#[cfg(test)]
mod handle_safe_tests {
    use super::{HandleKind, is_buffer_size_query, resolve_stack_index};

    #[test]
    fn resolve_stack_index_normalizes_positive_and_negative() {
        assert_eq!(resolve_stack_index(5, 1), 1);
        assert_eq!(resolve_stack_index(5, 5), 5);
        assert_eq!(resolve_stack_index(5, -1), 5);
        assert_eq!(resolve_stack_index(5, -5), 1);
    }

    #[test]
    fn handle_kind_name_from_raw_covers_all_libuv_types() {
        assert_eq!(HandleKind::name_from_raw(1), Some(c"async"));
        assert_eq!(HandleKind::name_from_raw(7), Some(c"pipe"));
        assert_eq!(HandleKind::name_from_raw(12), Some(c"tcp"));
        assert_eq!(HandleKind::name_from_raw(13), Some(c"timer"));
        assert_eq!(HandleKind::name_from_raw(16), Some(c"signal"));
        assert_eq!(HandleKind::name_from_raw(17), Some(c"file"));
        assert_eq!(HandleKind::name_from_raw(0), None);
        assert_eq!(HandleKind::name_from_raw(18), None);
        assert_eq!(super::super::ReqKind::name_from_raw(1), Some(c"req"));
        assert_eq!(super::super::ReqKind::name_from_raw(6), Some(c"fs"));
        assert_eq!(super::super::ReqKind::name_from_raw(10), Some(c"random"));
        assert_eq!(super::super::ReqKind::name_from_raw(0), None);
        assert_eq!(super::super::ReqKind::name_from_raw(11), None);
    }

    #[test]
    fn buffer_size_query_and_abstract_handle_kind_contract() {
        assert!(is_buffer_size_query(0));
        assert!(!is_buffer_size_query(4096));
        assert!(HandleKind::Handle.is_abstract());
        assert!(HandleKind::Stream.is_abstract());
        assert!(!HandleKind::Udp.is_abstract());
        assert!(!HandleKind::Tcp.is_abstract());
    }
}

#[cfg(test)]
pub(super) mod tests;
