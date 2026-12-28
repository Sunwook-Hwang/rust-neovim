//! Lua userdata and callback references for libuv handles.
//!
//! A handle is one allocation, counted by `Arc`: one count is held by the handle itself until
//! libuv is done with it (`held`), and each method call or callback takes one more. So the data
//! outlives a callback that closes the handle and runs the loop again.

use super::native::{
    self as uv, Closed, Fresh, Handle, HandleStorage, Initialized, Kind, Loop, Native, OnEvent,
    Open, Stream, Text,
};
use super::{
    CallbackSlot, Ctx, HandleKind, LuaRef, LuvCtx, LuvStack, NOREF, REFNIL, RawHandle, SafeMethod,
};
use core::{
    ffi::CStr,
    marker::PhantomData,
    ops::Deref,
    ptr,
    sync::atomic::{AtomicI32, AtomicUsize, Ordering::Relaxed},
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
    ctx: AtomicUsize,
    pub(super) extra: HandleExtra,
    // Lua can invoke __gc while the registry still owns the userdata.
    rooted_userdata: LuaRef,
    own: HandleStorage,
    /// The handle that has the requests made after close(). `None` in the cell: the close callback
    /// ran, and none is made any more.
    stand_in: OnceLock<Option<HandleStorage>>,
    /// The datagrams that libuv takes after close() and never sends.
    unsent: RwLock<Vec<Unsent>>,
    /// Reusable read/recv buffer pool: `spare` is lent to `lent` during active reads so nested
    /// `uv.run('nowait')` callbacks (e.g. `UDP_MMSG_CHUNK`) allocate an isolated buffer instead of
    /// overwriting still-pending chunks.
    read_bufs: RwLock<ReadBufPool>,
}

#[derive(Default)]
struct ReadBufPool {
    spare: Vec<u8>,
    lent: Vec<Vec<u8>>,
}

impl ReadBufPool {
    fn allocate(&mut self, size: usize) -> Buffer {
        if size == 0 {
            return Buffer::new(ptr::null_mut(), 0);
        }
        let mut buf = core::mem::take(&mut self.spare);
        if buf.len() < size {
            buf.resize(size, 0);
        }
        self.lent.push(buf);
        let ptr = self
            .lent
            .last_mut()
            .expect("just pushed buffer")
            .as_mut_ptr();
        Buffer::new(ptr, size)
    }

    fn slice_for(&self, buffer: Option<&Buffer>, len: usize) -> &[u8] {
        let Some(buffer) = buffer.filter(|b| !b.base.is_null() && len > 0) else {
            return &[];
        };
        let addr = buffer.base.addr();
        for buf in self.lent.iter().rev() {
            if let Some(offset) = addr.checked_sub(buf.as_ptr().addr())
                && let Some(end) = offset.checked_add(len)
                && let Some(slice) = buf.get(offset..end)
            {
                return slice;
            }
        }
        &[]
    }

    fn release(&mut self, buffer: Option<&Buffer>) {
        let Some(addr) = buffer.filter(|b| !b.base.is_null()).map(|b| b.base.addr()) else {
            return;
        };
        if let Some(pos) = self.lent.iter().rposition(|buf| {
            let start = buf.as_ptr().addr();
            addr >= start && addr < start.saturating_add(buf.len())
        }) {
            let buf = self.lent.swap_remove(pos);
            if self.spare.capacity() < buf.capacity() {
                self.spare = buf;
            }
        }
    }
}

struct Unsent {
    /// The root of the request.
    req: LuaRef,
    status: i32,
    size: usize,
}

/// A handle of type `K` whose storage lives as long as this value.
pub(super) struct Live<K = Handle>(Arc<HandleData>, PhantomData<fn(K)>);

impl<K> Deref for Live<K> {
    type Target = HandleData;

    fn deref(&self) -> &HandleData {
        &self.0
    }
}

impl<K: Kind> Live<K> {
    pub(super) fn native(&self) -> Native<'_, K> {
        self.own.as_native::<K>()
    }

    fn stand_in(&self) -> Option<Native<'_, K>> {
        let stand_in = self.stand_in.get()?.as_ref()?;
        Some(stand_in.as_native::<K>())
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
    fn init<'h>(loop_: Loop, handle: Fresh<'h, Self>) -> Initialized<'h>;
}

impl Submits for uv::Pipe {
    fn init<'h>(loop_: Loop, handle: Fresh<'h, Self>) -> Initialized<'h> {
        uv::uv_pipe_init(loop_, handle, 0)
    }
}

impl Submits for uv::Tcp {
    fn init<'h>(loop_: Loop, handle: Fresh<'h, Self>) -> Initialized<'h> {
        uv::uv_tcp_init(loop_, handle)
    }
}

impl Submits for uv::Udp {
    fn init<'h>(loop_: Loop, handle: Fresh<'h, Self>) -> Initialized<'h> {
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

    fn new_stand_in(&self) -> Option<HandleStorage> {
        let loop_ = self.ctx().loop_?;
        let made = HandleStorage::init::<K>(|fresh| K::init(loop_, fresh)).ok()?;
        uv::uv_handle_set_data(made.as_native::<Handle>(), self.address());
        live_handles()
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(made.as_ptr().addr(), Arc::clone(&self.0));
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

/// Register the initialized handle in `storage`, pushing its userdata onto the top of the stack.
#[inline(never)]
fn setup<K: Kind>(s: LuvStack, ctx: Ctx, storage: HandleStorage, extra: HandleExtra) -> Live<K> {
    s.inner().push_copy_userdata::<RawHandle>(storage.as_ptr());
    s.get_registry_field(K::KIND.metatable());
    s.set_metatable(-2);
    s.push_value(-1);
    let reference = s.ref_registry();
    let own_addr = storage.as_ptr().addr();
    let data = Arc::new(HandleData {
        reference: AtomicI32::new(reference),
        callbacks: [const { AtomicI32::new(NOREF) }; 2],
        ctx: AtomicUsize::new(ctx.addr()),
        extra,
        rooted_userdata: reference,
        own: storage,
        stand_in: OnceLock::new(),
        unsent: RwLock::default(),
        read_bufs: RwLock::default(),
    });
    let live = Live::<K>(Arc::clone(&data), PhantomData);
    uv::uv_handle_set_data(live.native().any(), live.address());
    live_handles()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(own_addr, data);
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

    /// Gives libuv's `on_alloc` callback a lent buffer from this handle's reusable pool.
    pub(super) fn allocate_read_buf(&self, size: usize, buffer: &mut Buffer) {
        let mut pool = self
            .read_bufs
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *buffer = pool.allocate(size);
    }

    /// Borrows the filled slice inside whichever lent buffer holds `buffer.base` (supporting
    /// `UDP_MMSG_CHUNK` sub-slices and nested `uv.run` reads). Drops the lock before returning.
    pub(super) fn with_read_slice(
        &self,
        buffer: Option<&Buffer>,
        len: usize,
        f: impl FnOnce(&[u8]),
    ) {
        let pool = self
            .read_bufs
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        f(pool.slice_for(buffer, len));
    }

    /// Returns the lent buffer holding `buffer.base` to the reusable spare slot.
    pub(super) fn release_read_buf(&self, buffer: Option<&Buffer>) {
        let mut pool = self
            .read_bufs
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        pool.release(buffer);
    }

    /// The value of libuv's data slot, and the key in `LUV_HANDLES`.
    fn address(&self) -> *mut core::ffi::c_void {
        ptr::from_ref(self).cast_mut().cast()
    }

    pub(super) fn ctx(&self) -> LuvCtx<'static> {
        Ctx(self.ctx.load(Relaxed)).get()
    }

    fn mark_closed(&self, closed: Closed<'_>) {
        self.own.mark_closed(closed);
        if let Some(Some(stand_in)) = self.stand_in.get() {
            stand_in.mark_closed(closed);
        }
    }

    /// Call the Lua callback in `slot` with the `nargs` values on the top of the stack.
    #[inline(never)]
    pub(super) fn call_callback(&self, slot: CallbackSlot, nargs: i32) {
        self.call_callback_with(self.ctx(), slot, nargs);
    }

    /// Call the Lua callback in `slot` using an already-resolved `LuvCtx`.
    #[inline(never)]
    pub(super) fn call_callback_with(&self, ctx: LuvCtx<'static>, slot: CallbackSlot, nargs: i32) {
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

    /// Like [`Self::free`], using `s` directly (safe during `__gc` even before/after `loop_gc`).
    fn free_with(&self, s: LuvStack) {
        if self.reference.load(Relaxed) == REFNIL {
            // Early __gc leaves the userdata rooted, so methods can still close it.
            // Clear the slot as its native allocation is actually being freed.
            s.raw_geti(REGISTRY, self.rooted_userdata);
            let raw = self.own.as_ptr();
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
        let own_addr = self.own.as_ptr().addr();
        let stand_in_addr = self
            .stand_in
            .get()
            .and_then(Option::as_ref)
            .map(|s| s.as_ptr().addr());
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

pub(super) extern "C-unwind" fn close_cb(closed: Closed<'_>) {
    let handle = closed.native();
    let Some(data) = HandleData::of(handle) else {
        return;
    };
    data.mark_closed(closed);
    let ctx = data.ctx();
    if !data.requests_ended(handle, close_cb, ctx.state) {
        return;
    }
    if let HandleExtra::SeesTurns(turns) = &data.extra {
        turns.write().unwrap_or_else(PoisonError::into_inner).take();
    }
    if data.reference.load(Relaxed) > 0 {
        data.call_callback_with(ctx, CallbackSlot::Close, 0);
        data.unref(ctx.state);
    } else {
        data.free_with(ctx.state);
    }
}

extern "C-unwind" fn free_cb(closed: Closed<'_>) {
    let handle = closed.native();
    if let Some(data) = HandleData::of(handle) {
        data.mark_closed(closed);
        let ctx = data.ctx();
        if data.requests_ended(handle, free_cb, ctx.state) {
            data.free_with(ctx.state);
        }
    }
}

impl Live {
    /// Ends the requests that the closed `handle` leaves. False when a stand-in has some: `on_close`
    /// runs again for that one.
    fn requests_ended(&self, handle: Native<'_>, on_close: uv::OnClose, s: LuvStack) -> bool {
        if !is_stand_in(handle)
            && let Some(stand_in) = self.stand_in.get_or_init(|| None)
        {
            return !close_native(stand_in.as_native::<Handle>(), on_close);
        }
        let unsent = {
            let mut unsent = self.unsent.write().unwrap_or_else(PoisonError::into_inner);
            core::mem::take(&mut *unsent)
        };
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
    uv::uv_close(handle, on_close);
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
            handle.free_with(s);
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
    init: impl for<'h> FnOnce(Loop, Fresh<'h, K>) -> Initialized<'h>,
) -> Result<Live<K>, i32> {
    let ctx = super::context(s);
    let loop_ = ctx.get().open_loop(s);
    let storage = HandleStorage::init::<K>(|fresh| init(loop_, fresh))?;
    Ok(setup(s, ctx, storage, extra))
}

/// Register a process handle already passed to `uv_spawn`, pushing its userdata onto the stack.
pub(super) fn register_process(s: LuvStack, storage: HandleStorage) -> Live<uv::Process> {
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
    init: for<'h> extern "C-unwind" fn(Loop, Fresh<'h, K>) -> Initialized<'h>,
) -> i32 {
    new_with(s, |loop_, handle| init(loop_, handle))
}

/// `new` for an `init` that takes more values.
pub(super) fn new_with<K: Kind>(
    s: LuvStack,
    init: impl for<'h> FnOnce(Loop, Fresh<'h, K>) -> Initialized<'h>,
) -> i32 {
    created(s, create(s, HandleExtra::None, init))
}

/// `new` for a handle whose callback runs at every turn of the loop.
pub(super) fn new_turn<K: Kind>(
    s: LuvStack,
    init: for<'h> extern "C-unwind" fn(Loop, Fresh<'h, K>) -> Initialized<'h>,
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

    #[test]
    fn nested_read_buf_allocations_do_not_clobber_lent_mmsg_chunks() {
        use super::{Buffer, ReadBufPool};

        let mut pool = ReadBufPool::default();
        // Outer mmsg batch of two 16-byte chunks.
        let outer = pool.allocate(32);
        assert_eq!(pool.lent.len(), 1);
        pool.lent[0][..5].copy_from_slice(b"first");
        pool.lent[0][16..22].copy_from_slice(b"second");
        let chunk0 = Buffer::new(outer.base, 16);
        let chunk1 = Buffer::new(outer.base.wrapping_add(16), 16);
        assert_eq!(pool.slice_for(Some(&chunk0), 5), b"first");

        // Nested uv.run('nowait') allocates while outer batch is still lent.
        let inner = pool.allocate(32);
        assert_eq!(pool.lent.len(), 2);
        assert_ne!(inner.base, outer.base);
        pool.lent[1][..6].copy_from_slice(b"nested");
        assert_eq!(pool.slice_for(Some(&inner), 6), b"nested");
        pool.release(Some(&inner));
        assert_eq!(pool.lent.len(), 1);

        // Outer chunk 1 must still hold its original bytes untouched.
        assert_eq!(pool.slice_for(Some(&chunk1), 6), b"second");
        pool.release(Some(&outer));
        assert!(pool.lent.is_empty());

        // Subsequent non-nested allocation reuses the spare buffer without reallocating.
        let reused = pool.allocate(32);
        assert!(reused.base == outer.base || reused.base == inner.base);
        pool.release(Some(&reused));
        assert!(pool.lent.is_empty());
    }
}

#[cfg(test)]
pub(super) mod tests;
