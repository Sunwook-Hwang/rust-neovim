//! Lua userdata and callback references for libuv handles.

use super::{
    CallbackSlot, HandleKind, LuaRef, LuvCtx, LuvStack, NOREF, OwnedUvStorage, REFNIL, RawHandle,
    SafeMethod,
};
use crate::runtime_rs::uv::luv_handle as uv;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

use super::REGISTRY;
use super::thread_arg::ThreadArg;
use crate::event::loop_state::TurnsAreSeen;
use std::sync::Mutex;

/// Typed per-handle auxiliary state owned by `Box<HandleData>` (replaces raw `*mut c_void` + `extra_gc`).
pub(super) enum HandleExtra {
    None,
    AsyncArgs(Mutex<Vec<ThreadArg>>),
    UdpMmsgs(usize),
    /// Of a check or prepare handle that is not closed.
    SeesTurns(TurnsAreSeen),
}

pub(super) struct HandleData {
    reference: LuaRef,
    callbacks: [LuaRef; 2],
    pub(super) ctx: *mut LuvCtx,
    pub(super) extra: HandleExtra,
    // Lua can invoke __gc while the registry still owns the userdata.
    rooted_userdata: LuaRef,
    // Dropped last after all handle refs/extras are released.
    _storage: OwnedUvStorage,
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

#[inline(never)]
pub(super) fn alloc(s: LuvStack, kind: HandleKind) -> OwnedUvStorage {
    let mut storage = OwnedUvStorage::new_zeroed(uv::handle_size(kind as i32));
    let h = storage.as_mut_ptr();
    s.inner().push_copy_userdata(h);
    storage
}

fn discard_uninitialized(s: LuvStack, storage: OwnedUvStorage) {
    drop(storage);
    s.pop(1);
}

#[inline(never)]
pub(super) unsafe fn setup(
    s: LuvStack,
    ctx: *mut LuvCtx,
    mut storage: OwnedUvStorage,
    kind: HandleKind,
) -> *mut HandleData {
    let h = storage.as_mut_ptr();
    s.get_registry_field(kind.metatable());
    s.set_metatable(-2);
    s.push_value(-1);
    let reference = s.ref_registry();
    let data = Box::into_raw(Box::new(HandleData {
        reference,
        callbacks: [NOREF; 2],
        ctx,
        extra: HandleExtra::None,
        rooted_userdata: reference,
        _storage: storage,
    }));
    // SAFETY: caller passes alloc's handle and matching top userdata; `data` is an owned `Box<HandleData>`.
    unsafe { uv::set_handle_data(h, data.cast()) };
    s.get_registry_field(c"LUV_HANDLES");
    s.inner().push_lightuserdata(data.cast());
    s.push_bool(true);
    s.raw_set(-3);
    s.pop(1);
    data
}

pub(super) unsafe fn data(h: RawHandle) -> *mut HandleData {
    // SAFETY: caller provides a live native handle previously initialized by libuv or setup.
    unsafe { uv::handle_data(h).cast() }
}

/// Validated handle-selection target for `luv` handle, stream, and concrete-kind operations.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HandleTarget {
    Any,
    Stream,
    Kind(HandleKind),
}

fn is_live_handle(h: RawHandle, expected_kind: Option<HandleKind>) -> bool {
    if h.is_null() {
        return false;
    }
    // SAFETY: Caller validated `h` came from a registered `uv_handle` / concrete handle userdata.
    unsafe { !data(h).is_null() && expected_kind.is_none_or(|k| uv::kind(h) == k as i32) }
}

#[inline(never)]
pub(super) fn check_member(s: LuvStack, index: i32, registry: &CStr, message: &CStr) -> RawHandle {
    let top = s.get_top();
    let absolute = resolve_stack_index(top, index);
    if s.type_at(absolute) == 7 && s.obj_len(absolute) == size_of::<RawHandle>() {
        s.get_registry_field(registry);
        if s.inner().get_metatable(absolute) {
            s.raw_get(-2);
            if s.to_bool(-1) {
                s.set_top(top);
                if let Some(h) = s.inner().read_copy_userdata::<RawHandle>(absolute)
                    && is_live_handle(h, None)
                {
                    return h;
                }
            }
        }
        s.set_top(top);
    }
    s.arg_error(index, message);
}

pub(super) fn check(s: LuvStack, index: i32) -> RawHandle {
    check_member(s, index, c"uv_handle", c"Expected uv_handle userdata")
}

#[inline(never)]
pub(super) fn check_kind(s: LuvStack, index: i32, kind: HandleKind) -> RawHandle {
    let name = kind.metatable();
    let _ = s.inner().check_udata(index, name);
    if let Some(h) = s.inner().read_copy_userdata::<RawHandle>(index)
        && is_live_handle(h, Some(kind))
    {
        return h;
    }
    let msg = std::ffi::CString::new(format!("Expected {}_t", name.to_string_lossy()))
        .unwrap_or_else(|_| std::ffi::CString::new("Expected uv handle").unwrap());
    s.arg_error(index, &msg);
}

pub(super) fn check_target(s: LuvStack, index: i32, target: HandleTarget) -> RawHandle {
    match target {
        HandleTarget::Any => check(s, index),
        HandleTarget::Stream => super::stream::check(s, index),
        HandleTarget::Kind(kind) => check_kind(s, index, kind),
    }
}

#[inline(never)]
pub(super) fn set_callback(s: LuvStack, data: &mut HandleData, slot: CallbackSlot, index: i32) {
    s.check_callable(index);
    let id = slot as usize;
    s.inner().unref_registry(REGISTRY, data.callbacks[id]);
    s.push_value(index);
    data.callbacks[id] = s.ref_registry();
}

#[inline(never)]
pub(super) unsafe fn call_callback(data: *mut HandleData, slot: CallbackSlot, nargs: i32) {
    // SAFETY: data remains rooted through the call and nargs arguments are already on ctx.state.
    unsafe {
        let ctx = (*data).ctx;
        let s = LuvStack::from_raw((*ctx).state);
        let reference = (*data).callbacks[slot as usize];
        if reference == NOREF {
            s.set_top(-nargs - 1);
        } else {
            s.raw_geti(REGISTRY, reference);
            if nargs > 0 {
                s.inner().insert(-1 - nargs);
            }
            ((*ctx).event_pcall.expect("initialized luv event hook"))(s.raw(), nargs, 0, 0);
        }
    }
}

pub(super) fn push_handle(s: LuvStack, data: &HandleData) {
    s.raw_geti(REGISTRY, data.reference);
}

pub(super) fn unref_handle(s: LuvStack, data: &mut HandleData) {
    s.inner().unref_registry(REGISTRY, data.reference);
    data.reference = NOREF;
    for reference in &mut data.callbacks {
        s.inner().unref_registry(REGISTRY, *reference);
        *reference = NOREF;
    }
}

pub(super) unsafe extern "C-unwind" fn close_cb(h: RawHandle) {
    // SAFETY: libuv returns the same registered allocation; explicit close retains refs through the callback.
    unsafe {
        let data = data(h);
        if !data.is_null() {
            if matches!((*data).extra, HandleExtra::SeesTurns(_)) {
                (*data).extra = HandleExtra::None;
            }
            if (*data).reference > 0 {
                let s = LuvStack::from_raw((*(*data).ctx).state);
                call_callback(data, CallbackSlot::Close, 0);
                unref_handle(s, &mut *data);
            } else {
                free_handle(h);
            }
        }
    }
}

unsafe extern "C-unwind" fn free_handle(h: RawHandle) {
    // SAFETY: called once after the final libuv use, while the associated registry is still alive.
    unsafe {
        let data = data(h);
        if !data.is_null() {
            let owned = Box::from_raw(data);
            let s = LuvStack::from_raw((*owned.ctx).state);
            if owned.reference == REFNIL {
                // Early __gc leaves the userdata rooted, so methods can still close it.
                // Clear the slot as its native allocation is actually being freed.
                s.raw_geti(REGISTRY, owned.rooted_userdata);
                if s.type_at(-1) == 7 && s.obj_len(-1) == size_of::<RawHandle>() {
                    let slot = s.inner().to_userdata(-1).cast::<RawHandle>();
                    if slot.read() == h {
                        slot.write(ptr::null_mut());
                    }
                }
                s.pop(1);
            }
            s.get_registry_field(c"LUV_HANDLES");
            s.inner().push_lightuserdata(data.cast());
            s.push_nil();
            s.raw_set(-3);
            s.pop(1);
            drop(owned);
        }
    }
}

fn gc(s: LuvStack) -> i32 {
    if s.type_at(1) != 7 || s.obj_len(1) != size_of::<RawHandle>() {
        return 0;
    }
    let slot = s.inner().to_userdata(1).cast::<RawHandle>();
    // SAFETY: concrete handle metatables install this finalizer on pointer-sized full userdata.
    unsafe {
        if slot.read().is_null() {
            return 0;
        }
        let h = check(s, 1);
        let data = data(h);
        if (*data).reference == NOREF {
            slot.write(ptr::null_mut());
            if uv::handle_is_closing(h) == 0 {
                uv::close(h, free_handle);
            } else {
                free_handle(h);
            }
        } else {
            (*data).reference = REFNIL;
        }
    }
    0
}

fn kind_of(s: LuvStack) -> (RawHandle, i32) {
    let h = check(s, 1);
    let kind = query_target_const(s, HandleTarget::Any, uv::kind);
    (h, kind)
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
    let h = check(s, 1);
    // SAFETY: check validates the handle; libuv retains it through close_cb using its userdata root.
    unsafe {
        if uv::handle_is_closing(h) != 0 {
            s.raise_error(format!("handle {h:p} is already closing"));
        }
        if has_cb {
            set_callback(s, &mut *data(h), CallbackSlot::Close, 2);
        }
        uv::close(h, close_cb);
    }
    0
}

fn handle_predicate(s: LuvStack, query: unsafe extern "C" fn(*const c_void) -> i32) -> i32 {
    let status = query_target_const(s, HandleTarget::Any, query);
    if status < 0 {
        return s.push_error(status);
    }
    s.push_bool(status != 0);
    1
}

fn is_active(s: LuvStack) -> i32 {
    handle_predicate(s, uv::is_active)
}

fn is_closing(s: LuvStack) -> i32 {
    handle_predicate(s, uv::handle_is_closing)
}

fn has_ref(s: LuvStack) -> i32 {
    handle_predicate(s, uv::has_ref)
}

fn handle_void_op(s: LuvStack, op: unsafe extern "C" fn(RawHandle)) -> i32 {
    query_target_mut(s, HandleTarget::Any, op);
    0
}

fn add_ref(s: LuvStack) -> i32 {
    handle_void_op(s, uv::add_ref)
}

fn unref(s: LuvStack) -> i32 {
    handle_void_op(s, uv::unref_handle)
}

fn buffer_size(s: LuvStack, send: bool) -> i32 {
    let raw = check(s, 1);
    let mut value = if s.type_at(2) > 0 {
        s.check_integer(2) as i32
    } else {
        0
    };
    let querying = is_buffer_size_query(value);
    // SAFETY: the native call writes to a local integer and uses a validated live handle.
    let status = unsafe { uv::buffer_size(raw, send, &mut value) };
    if status >= 0 && querying {
        s.push_integer(value as isize);
        1
    } else {
        s.push_result(status)
    }
}

fn send_buffer_size(s: LuvStack) -> i32 {
    buffer_size(s, true)
}

fn recv_buffer_size(s: LuvStack) -> i32 {
    buffer_size(s, false)
}

fn fileno(s: LuvStack) -> i32 {
    match query_rust_mut(s, HandleTarget::Any, uv::fileno) {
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
pub(super) unsafe extern "C" fn simple_event_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized libuv handle whose data was set by `handle::setup`.
    unsafe {
        let d = data(raw);
        if !d.is_null() {
            call_callback(d, CallbackSlot::Event, 0);
        }
    }
}

/// Unified handle lifecycle: allocates userdata, runs `init(loop_, raw)`, rolls back on error,
/// and registers `HandleData` before invoking `configure(&mut HandleData)`.
pub(super) fn init_handle_with<F, C>(s: LuvStack, kind: HandleKind, init: F, configure: C) -> i32
where
    F: FnOnce(*mut c_void, RawHandle) -> i32,
    C: FnOnce(&mut HandleData),
{
    // SAFETY: `s.raw()` is a live Lua state; `alloc` creates userdata and `setup` roots it on success.
    unsafe {
        let ctx = super::context(s);
        let mut storage = alloc(s, kind);
        let raw = storage.as_mut_ptr();
        let ret = init((*ctx).loop_, raw);
        if ret < 0 {
            discard_uninitialized(s, storage);
            return s.push_error(ret);
        }
        let d = setup(s, ctx, storage, kind);
        configure(&mut *d);
    }
    1
}

/// Allocate and initialize a simple loop handle (`idle`, `check`, `prepare`, `timer`, `tcp`).
pub(super) fn init_simple_handle(
    s: LuvStack,
    kind: HandleKind,
    init: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32,
) -> i32 {
    init_handle_with_extra(s, kind, init, HandleExtra::None)
}

/// `init_simple_handle` for a handle whose callback runs at every turn of the loop.
pub(super) fn init_turn_handle(
    s: LuvStack,
    kind: HandleKind,
    init: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32,
) -> i32 {
    init_handle_with_extra(s, kind, init, HandleExtra::SeesTurns(TurnsAreSeen::begin()))
}

fn init_handle_with_extra(
    s: LuvStack,
    kind: HandleKind,
    init: unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32,
    extra: HandleExtra,
) -> i32 {
    init_handle_with(
        s,
        kind,
        |loop_, raw| {
            // SAFETY: `loop_` is the live event loop and `raw` is freshly allocated for `kind`.
            unsafe { init(loop_, raw) }
        },
        |data| data.extra = extra,
    )
}

/// Allocate and initialize a handle taking one argument with an optional post-setup configurator.
pub(super) fn init_handle_arg_with<T>(
    s: LuvStack,
    kind: HandleKind,
    arg: T,
    init: unsafe extern "C" fn(*mut c_void, *mut c_void, T) -> i32,
    configure: impl FnOnce(&mut HandleData),
) -> i32 {
    init_handle_with(
        s,
        kind,
        |loop_, raw| {
            // SAFETY: `loop_` is the live event loop and `raw` is freshly allocated for `kind`.
            unsafe { init(loop_, raw, arg) }
        },
        configure,
    )
}

/// Allocate and initialize a handle taking one scalar argument (`poll`, `pipe`, `tcp_ex`).
pub(super) fn init_handle_arg<T>(
    s: LuvStack,
    kind: HandleKind,
    arg: T,
    init: unsafe extern "C" fn(*mut c_void, *mut c_void, T) -> i32,
) -> i32 {
    init_handle_arg_with(s, kind, arg, init, |_| {})
}

/// Allocate and initialize a handle taking two scalar arguments (`tty`).
pub(super) fn init_handle_arg2<A, B>(
    s: LuvStack,
    kind: HandleKind,
    a: A,
    b: B,
    init: unsafe extern "C" fn(*mut c_void, *mut c_void, A, B) -> i32,
) -> i32 {
    init_handle_with(
        s,
        kind,
        |loop_, raw| {
            // SAFETY: `loop_` is the live event loop and `raw` is freshly allocated for `kind`.
            unsafe { init(loop_, raw, a, b) }
        },
        |_| {},
    )
}

/// Allocate and initialize a handle taking an integer fd/socket argument (`poll`, `socket_poll`).
pub(super) fn init_fd_handle(
    s: LuvStack,
    kind: HandleKind,
    init: unsafe extern "C" fn(*mut c_void, *mut c_void, i32) -> i32,
) -> i32 {
    let fd = s.check_integer(1) as i32;
    init_handle_arg(s, kind, fd, init)
}

/// Start a simple 0-argument event handle (`idle`, `check`, `prepare`).
pub(super) fn start_simple_handle(
    s: LuvStack,
    kind: HandleKind,
    start: unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn(*mut c_void)) -> i32,
) -> i32 {
    // SAFETY: `check_kind` validates the live handle before setting its callback and starting it.
    let status = unsafe {
        let raw = check_kind(s, 1, kind);
        set_callback(s, &mut *data(raw), CallbackSlot::Event, 2);
        start(raw, simple_event_cb)
    };
    s.push_result(status)
}

/// Start a handle with callback at `cb_idx` and two start arguments (`poll_start`, `udp_recv_start`).
pub(super) fn start_handle_arg2<A, B>(
    s: LuvStack,
    kind: HandleKind,
    cb_idx: i32,
    a: impl FnOnce(LuvStack) -> A,
    b: B,
    start: unsafe extern "C" fn(*mut c_void, A, B) -> i32,
) -> i32 {
    // SAFETY: `check_kind` validates the live handle before anchoring its callback and starting it.
    let status = unsafe {
        let raw = check_kind(s, 1, kind);
        let a = a(s);
        set_callback(s, &mut *data(raw), CallbackSlot::Event, cb_idx);
        start(raw, a, b)
    };
    s.push_result(status)
}

/// Invoke a 1-argument libuv status operation on a validated handle (`stop`, `again`, etc.).
pub(super) fn run_handle_op(
    s: LuvStack,
    kind: HandleKind,
    op: unsafe extern "C" fn(*mut c_void) -> i32,
) -> i32 {
    s.push_result(query_mut(s, kind, op))
}

/// Invoke a 1-argument libuv operation taking `(*mut c_void, A) -> R` on a validated handle target.
pub(super) fn call_target_arg<A, R>(
    s: LuvStack,
    target: HandleTarget,
    arg: impl FnOnce(LuvStack) -> A,
    op: unsafe extern "C" fn(*mut c_void, A) -> R,
) -> R {
    // The handle is argument 1 and is checked before the others are read, as in luv.
    let raw = check_target(s, 1, target);
    let arg = arg(s);
    // SAFETY: `check_target` validates the live handle before invoking `op`.
    unsafe { op(raw, arg) }
}

/// Invoke a 1-argument libuv operation taking `(*mut c_void, A) -> R` on a validated handle.
pub(super) fn call_handle_arg<A, R>(
    s: LuvStack,
    kind: HandleKind,
    arg: impl FnOnce(LuvStack) -> A,
    op: unsafe extern "C" fn(*mut c_void, A) -> R,
) -> R {
    call_target_arg(s, HandleTarget::Kind(kind), arg, op)
}

/// Invoke a libuv handle operation taking a NUL-terminated string argument (`pipe_bind`, `udp_set_multicast_interface`).
pub(super) fn run_handle_cstr_op(
    s: LuvStack,
    kind: HandleKind,
    arg_idx: i32,
    op: unsafe extern "C" fn(*mut c_void, *const core::ffi::c_char) -> i32,
) -> i32 {
    let arg = |s: LuvStack| s.check_cstr_ptr(arg_idx).cast();
    s.push_result(call_handle_arg(s, kind, arg, op))
}

/// Invoke a libuv handle operation taking an `i32` parameter (`open`, `nodelay`, `set_ttl`, etc.).
pub(super) fn run_handle_op_i32(
    s: LuvStack,
    kind: HandleKind,
    arg: impl FnOnce(LuvStack) -> i32,
    op: unsafe extern "C" fn(*mut c_void, i32) -> i32,
) -> i32 {
    s.push_result(call_handle_arg(s, kind, arg, op))
}

/// Invoke a libuv handle operation taking two parameters (`tcp_keepalive`, `udp_open_ex`, `bind`).
pub(super) fn run_handle_op_arg2<A, B>(
    s: LuvStack,
    kind: HandleKind,
    args: impl FnOnce(LuvStack) -> (A, B),
    op: unsafe extern "C" fn(*mut c_void, A, B) -> i32,
) -> i32 {
    let raw = check_kind(s, 1, kind);
    let (a, b) = args(s);
    // SAFETY: `check_kind` validates the live handle before invoking `op`.
    let status = unsafe { op(raw, a, b) };
    s.push_result(status)
}

/// Start a path watcher (`fs_event`, `fs_poll`) with callback at arg 4, path at arg 2, and `arg: u32`.
pub(super) fn start_path_watcher<Cb>(
    s: LuvStack,
    kind: HandleKind,
    cb: Cb,
    arg: impl FnOnce(LuvStack) -> u32,
    start: unsafe extern "C-unwind" fn(RawHandle, Cb, *const core::ffi::c_char, u32) -> i32,
) -> i32 {
    let h = check_kind(s, 1, kind);
    let path = s.check_cstr_ptr(2);
    let arg = arg(s);
    // SAFETY: `check_kind` validated `h`, `path` is a NUL-terminated Lua string rooted on stack,
    // and `set_callback` anchors the Lua callback for the lifetime of the watcher.
    let status = unsafe {
        set_callback(s, &mut *data(h), CallbackSlot::Event, 4);
        start(h, cb, path.cast(), arg)
    };
    s.push_result(status)
}

/// Query a scalar value from a validated libuv handle target (`*const c_void` ABI).
pub(super) fn query_target_const<T>(
    s: LuvStack,
    target: HandleTarget,
    op: unsafe extern "C" fn(*const c_void) -> T,
) -> T {
    let raw = check_target(s, 1, target);
    // SAFETY: `check_target` validates the live handle before invoking `op`.
    unsafe { op(raw) }
}

/// Query a scalar value from a validated libuv handle target (`*mut c_void` ABI).
pub(super) fn query_target_mut<T>(
    s: LuvStack,
    target: HandleTarget,
    op: unsafe extern "C" fn(*mut c_void) -> T,
) -> T {
    let raw = check_target(s, 1, target);
    // SAFETY: `check_target` validates the live handle before invoking `op`.
    unsafe { op(raw) }
}

/// Invoke a Rust `unsafe fn(RawHandle) -> T` operation on a validated handle target.
pub(super) fn query_rust_mut<T>(
    s: LuvStack,
    target: HandleTarget,
    op: unsafe fn(RawHandle) -> T,
) -> T {
    let raw = check_target(s, 1, target);
    // SAFETY: `check_target` validates the live handle before invoking `op`.
    unsafe { op(raw) }
}

/// Query a scalar value from a validated libuv handle (`*const c_void` ABI).
pub(super) fn query_const<T>(
    s: LuvStack,
    kind: HandleKind,
    op: unsafe extern "C" fn(*const c_void) -> T,
) -> T {
    query_target_const(s, HandleTarget::Kind(kind), op)
}

/// Query a scalar value from a validated libuv handle (`*mut c_void` ABI).
pub(super) fn query_mut<T>(
    s: LuvStack,
    kind: HandleKind,
    op: unsafe extern "C" fn(*mut c_void) -> T,
) -> T {
    query_target_mut(s, HandleTarget::Kind(kind), op)
}

/// Query an integer metric from a validated libuv handle (`*const c_void`) and push it to Lua.
pub(super) fn run_handle_int_query<T>(
    s: LuvStack,
    kind: HandleKind,
    op: unsafe extern "C" fn(*const c_void) -> T,
    to_isize: fn(T) -> isize,
) -> i32 {
    s.push_integer(to_isize(query_const(s, kind, op)));
    1
}

/// Query an integer metric from a validated libuv handle (`*mut c_void`) and push it to Lua.
pub(super) fn run_handle_mut_int_query<T>(
    s: LuvStack,
    kind: HandleKind,
    op: unsafe extern "C" fn(*mut c_void) -> T,
    to_isize: fn(T) -> isize,
) -> i32 {
    s.push_integer(to_isize(query_mut(s, kind, op)));
    1
}

/// Invoke a void libuv handle mutator taking one scalar argument (`pipe_pending_instances`, `timer_set_repeat`).
pub(super) fn run_handle_void_op_arg<T>(
    s: LuvStack,
    kind: HandleKind,
    arg: impl FnOnce(LuvStack) -> T,
    op: unsafe extern "C" fn(*mut c_void, T),
) -> i32 {
    call_handle_arg(s, kind, arg, op);
    0
}

/// Query a path string from a validated handle into a stack buffer (`fs_event_getpath`, `fs_poll_getpath`).
pub(super) fn run_handle_path_query<const N: usize>(
    s: LuvStack,
    kind: HandleKind,
    op: unsafe fn(RawHandle, &mut [u8]) -> Result<usize, i32>,
) -> i32 {
    let mut path = [0u8; N];
    // SAFETY: `check_kind` validates the handle; `op` returns the initialized byte length on `Ok`.
    match unsafe { op(check_kind(s, 1, kind), &mut path) } {
        Ok(len) => {
            s.push_bytes(&path[..len]);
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
