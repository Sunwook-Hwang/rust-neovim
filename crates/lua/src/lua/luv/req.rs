//! Lua request userdata, registry roots, and the request methods.

use super::native::{self, Req};
use super::{Ctx, LuaRef, LuvCtx, LuvStack, NOREF, REGISTRY, ReqKind, SafeLuaFn, SafeMethod};
use crate::ffi::libuv::uv_req_size;
use core::ffi::{CStr, c_void};
use core::{
    cell::{Cell, Ref, RefCell},
    mem::ManuallyDrop,
    ptr::{self, NonNull},
};
use std::rc::Rc;

const USERDATA: i32 = 7;
const UV_REQ: &CStr = c"uv_req";
const UV_FS_SCANDIR: &CStr = c"uv_fs_scandir";

/// Typed ownership for per-request auxiliary data (replaces raw `libc::malloc` + `MULTIREF` sentinel).
pub(super) enum ReqPayload {
    None,
    SingleRef(LuaRef),
    MultiRef(Vec<LuaRef>),
    ReadBuf(Vec<u8>),
}

/// The state of a request. The request holds one count of it until it is detached.
pub(super) struct ReqData {
    pub(super) req_ref: LuaRef,
    pub(super) callback_ref: Cell<LuaRef>,
    payload: RefCell<ReqPayload>,
    ctx: Ctx,
    held: RefCell<Option<Rc<ReqData>>>,
    /// The userdata of the request, rooted by `req_ref`.
    raw: NonNull<c_void>,
}

impl ReqData {
    /// The data of a request that `alloc` made and nothing has detached.
    pub(super) fn of(req: Req<'_>) -> Option<Rc<ReqData>> {
        let data = native::uv_req_get_data(req).cast::<ReqData>();
        if data.is_null() {
            return None;
        }
        // SAFETY: `alloc` stored the address of the `Rc`, and `detach` clears it before the count
        // of the request goes away. `ManuallyDrop` leaves that count where it is.
        let held = ManuallyDrop::new(unsafe { Rc::from_raw(data) });
        Some(Rc::clone(&held))
    }

    /// The request itself. It must not be used after `cleanup`.
    pub(super) fn native(&self) -> Req<'_> {
        // SAFETY: `raw` is the storage of the request, rooted in the registry by `req_ref`.
        unsafe { Req::from_raw(self.raw) }
    }

    pub(super) fn ctx(&self) -> LuvCtx {
        self.ctx.get()
    }

    /// The Lua state that runs the callback.
    pub(super) fn stack(&self) -> LuvStack {
        self.ctx().state
    }

    /// Invalidate the request's methods.
    pub(super) fn detach(&self) {
        native::uv_req_set_data(self.native(), ptr::null_mut());
        let held = self.held.take();
        drop(held);
    }

    /// Call the callback with the `nargs` values on the top of the stack.
    #[inline(never)]
    pub(super) fn fulfill(&self, nargs: i32) {
        let ctx = self.ctx();
        let s = ctx.state;
        let callback = self.callback_ref.get();
        if callback == NOREF {
            s.set_top(-nargs - 1);
            return;
        }
        s.raw_geti(REGISTRY, callback);
        if nargs != 0 {
            s.inner().insert(-nargs - 1);
        }
        ctx.call_event(nargs);
    }

    /// Release the registry roots of a detached request.
    #[inline(never)]
    pub(super) fn cleanup(&self, s: LuvStack) {
        s.inner().unref_registry(REGISTRY, self.req_ref);
        s.inner().unref_registry(REGISTRY, self.callback_ref.get());
        self.unref_payload(s);
    }

    /// Whether this request currently roots any Lua registry payload.
    pub(super) fn has_payload_ref(&self) -> bool {
        matches!(
            *self.payload.borrow(),
            ReqPayload::SingleRef(r) if r != NOREF
        ) || matches!(&*self.payload.borrow(), ReqPayload::MultiRef(refs) if !refs.is_empty())
    }

    /// Return the single rooted registry reference, or `NOREF` if none.
    pub(super) fn single_ref(&self) -> LuaRef {
        match *self.payload.borrow() {
            ReqPayload::SingleRef(r) => r,
            _ => NOREF,
        }
    }

    /// Release any registry references held by `payload` and reset it to `ReqPayload::None`.
    pub(super) fn unref_payload(&self, s: LuvStack) {
        match self.payload.replace(ReqPayload::None) {
            ReqPayload::None | ReqPayload::ReadBuf(_) => {}
            ReqPayload::SingleRef(r) => {
                s.inner().unref_registry(REGISTRY, r);
            }
            ReqPayload::MultiRef(refs) => {
                for r in refs {
                    s.inner().unref_registry(REGISTRY, r);
                }
            }
        }
    }

    /// Retain a table-of-strings set of registry references in `payload`.
    pub(super) fn set_multi_refs(&self, refs: Vec<LuaRef>) {
        self.payload.replace(ReqPayload::MultiRef(refs));
    }

    /// Attach a Safe Rust `Vec<u8>` read buffer and return a raw mutable pointer to its storage.
    pub(super) fn set_read_buf(&self, buf: Vec<u8>) -> *mut u8 {
        self.payload.replace(ReqPayload::ReadBuf(buf));
        match &mut *self.payload.borrow_mut() {
            ReqPayload::ReadBuf(v) => v.as_mut_ptr(),
            _ => unreachable!(),
        }
    }

    /// Borrow the first `len` bytes of the attached read buffer (clamped to buffer length).
    pub(super) fn read_buf_slice(&self, len: usize) -> Ref<'_, [u8]> {
        Ref::map(self.payload.borrow(), |payload| match payload {
            ReqPayload::ReadBuf(v) => &v[..len.min(v.len())],
            _ => &[],
        })
    }
}

/// Extract an optional callback at `index` into a registry reference (`NOREF` when absent).
#[inline(never)]
pub(super) fn continuation(s: LuvStack, index: i32) -> LuaRef {
    if s.type_at(index) <= 0 {
        return NOREF;
    }
    s.check_callable(index);
    s.push_value(index);
    s.ref_registry()
}

/// Push inline native request storage and transfer `callback` to its metadata.
#[inline(never)]
pub(super) fn alloc(s: LuvStack, kind: ReqKind, callback: LuaRef) -> Rc<ReqData> {
    let ctx = super::context(s);
    let raw = s.inner().new_userdata(uv_req_size(kind as i32));
    s.get_registry_field(UV_REQ);
    s.set_metatable(-2);
    s.push_value(-1);
    let req_ref = s.ref_registry();
    let data = Rc::new(ReqData {
        req_ref,
        callback_ref: Cell::new(callback),
        payload: RefCell::new(ReqPayload::None),
        ctx,
        held: RefCell::default(),
        raw: NonNull::new(raw).expect("Lua raises an error when it has no memory"),
    });
    data.held.replace(Some(Rc::clone(&data)));
    native::uv_req_set_data(data.native(), Rc::as_ptr(&data).cast_mut().cast());
    data
}

/// Retain the value at `index` in the VM's registry as `data`'s single payload reference.
pub(super) fn root_data(s: LuvStack, data: &ReqData, index: i32) {
    s.push_value(index);
    data.payload
        .replace(ReqPayload::SingleRef(s.ref_registry()));
}

/// Complete a submission: when libuv refused it (`status < 0`, so no callback comes), release the
/// request, whose userdata is on the top of the stack, and push the `(nil, err, name)` tuple;
/// otherwise return `1`.
pub(super) fn finish_submit(s: LuvStack, req: &ReqData, status: i32) -> i32 {
    if status < 0 {
        req.detach();
        req.cleanup(s);
        s.set_top(-2);
        return s.push_error(status);
    }
    1
}

/// Call `f` with the live request at `index`.
pub(super) fn with_request<R>(s: LuvStack, index: i32, f: impl FnOnce(Req<'_>) -> R) -> R {
    let mut wrapped = None;
    if s.type_at(index) == USERDATA && s.inner().get_metatable(index) {
        s.get_registry_field(UV_FS_SCANDIR);
        let is_scandir = s.inner().raw_equal(-1, -2);
        s.pop(2);
        if is_scandir {
            wrapped = s
                .inner()
                .read_copy_userdata::<*mut c_void>(index)
                .and_then(NonNull::new);
            if wrapped.is_none() {
                s.arg_error(index, c"Expected uv_req_t");
            }
        }
    }
    let raw = wrapped.or_else(|| {
        let raw = s.inner().check_udata(index, UV_REQ);
        (s.obj_len(index) >= uv_req_size(ReqKind::Req as i32))
            .then(|| NonNull::new(raw))
            .flatten()
    });
    let Some(raw) = raw else {
        s.arg_error(index, c"Expected uv_req_t");
    };
    // SAFETY: the metatable is that of `alloc`, or of the wrapper that roots such a request until
    // it clears its slot. The value on the stack keeps the storage for this call.
    let req = unsafe { Req::from_raw(raw) };
    if wrapped.is_none() && native::uv_req_get_data(req).is_null() {
        s.arg_error(index, c"Expected uv_req_t");
    }
    f(req)
}

fn kind_of(s: LuvStack, index: i32) -> (*mut c_void, i32) {
    with_request(s, index, |req| (req.as_ptr(), native::uv_req_get_type(req)))
}

fn tostring(s: LuvStack) -> i32 {
    let (req, kind) = kind_of(s, 1);
    let text = match ReqKind::name_from_raw(kind) {
        Some(name) => format!("uv_{}_t: {req:p}", name.to_string_lossy()),
        None => format!("uv_req_t: {req:p}"),
    };
    s.push_bytes(text.as_bytes());
    1
}

pub(super) fn cancel(s: LuvStack) -> i32 {
    s.push_result(with_request(s, 1, |req| native::uv_cancel(req)))
}

pub(super) fn get_type(s: LuvStack) -> i32 {
    let (_req, kind) = kind_of(s, 1);
    let name = ReqKind::name_from_raw(kind).map_or(&[][..], CStr::to_bytes);
    s.push_bytes(name);
    s.push_integer(kind as isize);
    2
}

pub(super) fn register_metatables(s: LuvStack, scandir_gc: SafeLuaFn) {
    const METHODS: &[SafeMethod] = &[(c"cancel", cancel), (c"get_type", get_type)];

    for (name, gc) in [(UV_REQ, None), (UV_FS_SCANDIR, Some(scandir_gc))] {
        s.new_metatable(name);
        s.register_safe_functions(&[(c"__tostring", tostring)]);
        s.create_table(0, METHODS.len() as i32);
        s.register_safe_functions(METHODS);
        s.set_field(-2, c"__index");
        if let Some(gc) = gc {
            s.register_safe_functions(&[(c"__gc", gc)]);
        }
        s.pop(1);
    }
}

#[cfg(test)]
mod req_safe_tests {
    use super::{Ctx, NOREF, ReqData, ReqPayload};
    use core::{
        cell::{Cell, RefCell},
        ptr,
    };

    fn empty_req_data() -> ReqData {
        ReqData {
            req_ref: NOREF,
            callback_ref: Cell::new(NOREF),
            payload: RefCell::new(ReqPayload::None),
            ctx: Ctx(ptr::null_mut()),
            held: RefCell::default(),
            raw: ptr::NonNull::dangling(),
        }
    }

    #[test]
    fn req_payload_single_multi_and_read_buf_invariants() {
        let d = empty_req_data();
        assert!(!d.has_payload_ref());
        assert_eq!(d.single_ref(), NOREF);
        assert_eq!(&*d.read_buf_slice(16), b"");

        d.payload.replace(ReqPayload::SingleRef(42));
        assert!(d.has_payload_ref());
        assert_eq!(d.single_ref(), 42);

        d.set_multi_refs(vec![7, 8, 9]);
        assert!(d.has_payload_ref());
        assert_eq!(d.single_ref(), NOREF);

        let ptr_buf = d.set_read_buf(b"hello world".to_vec());
        assert!(!ptr_buf.is_null());
        assert!(!d.has_payload_ref());
        assert_eq!(&*d.read_buf_slice(5), b"hello");
        assert_eq!(&*d.read_buf_slice(999), b"hello world");
    }
}
