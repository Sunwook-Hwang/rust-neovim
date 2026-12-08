//! Lua request userdata, registry roots, and the request methods.

use super::{LuaRef, LuvCtx, LuvStack, NOREF, REGISTRY, RawReq, ReqKind, SafeLuaFn, SafeMethod};
use crate::runtime_rs::uv::luv_req as native;
use core::ffi::CStr;
use core::{mem, ptr};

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

pub(super) struct ReqData {
    pub(super) req_ref: LuaRef,
    pub(super) callback_ref: LuaRef,
    pub(super) payload: ReqPayload,
    pub(super) ctx: *mut LuvCtx,
}

impl ReqData {
    /// Whether this request currently roots any Lua registry payload.
    pub(super) fn has_payload_ref(&self) -> bool {
        matches!(
            self.payload,
            ReqPayload::SingleRef(r) if r != NOREF
        ) || matches!(self.payload, ReqPayload::MultiRef(ref refs) if !refs.is_empty())
    }

    /// Return the single rooted registry reference, or `NOREF` if none.
    pub(super) fn single_ref(&self) -> LuaRef {
        match self.payload {
            ReqPayload::SingleRef(r) => r,
            _ => NOREF,
        }
    }

    /// Release any registry references held by `payload` and reset it to `ReqPayload::None`.
    pub(super) fn unref_payload(&mut self, s: LuvStack) {
        match mem::replace(&mut self.payload, ReqPayload::None) {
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
    pub(super) fn set_multi_refs(&mut self, refs: Vec<LuaRef>) {
        self.payload = ReqPayload::MultiRef(refs);
    }

    /// Attach a Safe Rust `Vec<u8>` read buffer and return a raw mutable pointer to its storage.
    pub(super) fn set_read_buf(&mut self, buf: Vec<u8>) -> *mut u8 {
        self.payload = ReqPayload::ReadBuf(buf);
        match &mut self.payload {
            ReqPayload::ReadBuf(v) => v.as_mut_ptr(),
            _ => unreachable!(),
        }
    }

    /// Borrow the first `len` bytes of the attached read buffer (clamped to buffer length).
    pub(super) fn read_buf_slice(&self, len: usize) -> &[u8] {
        match &self.payload {
            ReqPayload::ReadBuf(v) => &v[..len.min(v.len())],
            _ => &[],
        }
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
///
/// # Safety
/// `s` and `ctx` belong to the same live VM. `callback` is NOREF or an owned
/// registry reference from that VM. The request metatable is registered.
#[inline(never)]
pub(super) unsafe fn alloc(
    s: LuvStack,
    ctx: *mut LuvCtx,
    kind: ReqKind,
    callback: LuaRef,
) -> RawReq {
    let req = s.inner().new_userdata(native::size(kind as i32));
    s.get_registry_field(UV_REQ);
    s.set_metatable(-2);
    s.push_value(-1);
    let req_ref = s.ref_registry();

    let data = Box::into_raw(Box::new(ReqData {
        req_ref,
        callback_ref: callback,
        payload: ReqPayload::None,
        ctx,
    }));
    // SAFETY: `req` is a freshly allocated `uv_req_t` userdata; `data` is an owned `Box<ReqData>`.
    unsafe { native::set_data(req, data.cast()) };
    req
}

/// # Safety
/// `req` is a live request created by `alloc`; its metadata may be detached.
pub(super) unsafe fn data(req: RawReq) -> *mut ReqData {
    // SAFETY: the caller supplies a live Lua luv request with a defined data slot.
    unsafe { native::data(req).cast() }
}

/// Invalidate request methods and transfer metadata ownership to the caller.
///
/// # Safety
/// `req` is a live request created by `alloc` on the owning Lua thread.
pub(super) unsafe fn detach(req: RawReq) -> *mut ReqData {
    // SAFETY: the caller controls this live request's data slot.
    unsafe {
        let data = data(req);
        native::set_data(req, ptr::null_mut());
        data
    }
}

/// Retain the value at `index` in the VM's registry as `data`'s single payload reference.
pub(super) fn root_data(s: LuvStack, data: &mut ReqData, index: i32) {
    s.push_value(index);
    data.payload = ReqPayload::SingleRef(s.ref_registry());
}

/// Consume `nargs` arguments through the configured protected callback hook.
///
/// # Safety
/// `s` is the context's callback state with `nargs` arguments at the stack top.
/// `data` and its context are live and the context has an event hook.
#[inline(never)]
pub(super) unsafe fn fulfill(s: LuvStack, data: &ReqData, nargs: i32) {
    let callback = data.callback_ref;
    if callback == NOREF {
        s.set_top(-nargs - 1);
        return;
    }

    s.raw_geti(REGISTRY, callback);
    if nargs != 0 {
        s.inner().insert(-nargs - 1);
    }
    // SAFETY: callers push the arguments and hold the metadata's roots through this call.
    unsafe {
        let pcall = (*data.ctx)
            .event_pcall
            .expect("initialized luv callback hook");
        pcall(s.raw(), nargs, 0, 0);
    }
}

/// # Safety
/// The caller owns `data`, which came from `alloc` in the VM for `s`. The
/// native request will no longer expose or use this metadata or its payload.
#[inline(never)]
pub(super) unsafe fn cleanup(s: LuvStack, data: *mut ReqData) {
    // SAFETY: the caller owns the now-detached `Box<ReqData>` created by `alloc`.
    let mut req_data = unsafe { Box::from_raw(data) };
    s.inner().unref_registry(REGISTRY, req_data.req_ref);
    s.inner().unref_registry(REGISTRY, req_data.callback_ref);
    req_data.unref_payload(s);
}

fn check(s: LuvStack, index: i32) -> RawReq {
    if s.type_at(index) == USERDATA && s.inner().get_metatable(index) {
        s.get_registry_field(UV_FS_SCANDIR);
        let is_scandir = s.inner().raw_equal(-1, -2);
        s.pop(2);
        if is_scandir {
            if s.obj_len(index) == mem::size_of::<RawReq>() {
                // SAFETY: Metatable and size match our `uv_fs_scandir` `RawReq` userdata layout.
                let req = unsafe { s.inner().to_userdata(index).cast::<RawReq>().read() };
                if !req.is_null() {
                    return req;
                }
            }
            s.arg_error(index, c"Expected uv_req_t");
        }
    }

    let req = s.inner().check_udata(index, UV_REQ);
    // SAFETY: `check_udata` validated the `uv_req` metatable; `native::size` and `data` inspect the request header.
    let invalid =
        unsafe { s.obj_len(index) < native::size(ReqKind::Req as i32) || data(req).is_null() };
    if invalid {
        s.arg_error(index, c"Expected uv_req_t");
    }
    req
}

fn tostring(s: LuvStack) -> i32 {
    let req = check(s, 1);
    // SAFETY: `check` validated `req` as a live `uv_req_t`; `kind_name` returns a static C string or null.
    let text = unsafe {
        let name = native::kind_name(native::kind(req));
        if name.is_null() {
            format!("uv_req_t: {req:p}")
        } else {
            let kind_name = CStr::from_ptr(name.cast()).to_string_lossy();
            format!("uv_{kind_name}_t: {req:p}")
        }
    };
    s.push_bytes(text.as_bytes());
    1
}

pub(super) fn cancel(s: LuvStack) -> i32 {
    let req = check(s, 1);
    // SAFETY: `check` validated `req` as a live `uv_req_t`; the native completion still owns cleanup.
    let status = unsafe { native::cancel(req) };
    s.push_result(status)
}

pub(super) fn get_type(s: LuvStack) -> i32 {
    let req = check(s, 1);
    // SAFETY: `check` validated `req` as a live `uv_req_t`; `kind_name` returns a static C string or null.
    let (kind, name) = unsafe {
        let kind = native::kind(req);
        let name_ptr = native::kind_name(kind);
        let name = if name_ptr.is_null() {
            b"" as &[u8]
        } else {
            CStr::from_ptr(name_ptr.cast()).to_bytes()
        };
        (kind, name)
    };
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
    use super::{NOREF, ReqData, ReqPayload, ptr};

    fn empty_req_data() -> ReqData {
        ReqData {
            req_ref: NOREF,
            callback_ref: NOREF,
            payload: ReqPayload::None,
            ctx: ptr::null_mut(),
        }
    }

    #[test]
    fn req_payload_single_multi_and_read_buf_invariants() {
        let mut d = empty_req_data();
        assert!(!d.has_payload_ref());
        assert_eq!(d.single_ref(), NOREF);
        assert_eq!(d.read_buf_slice(16), b"");

        d.payload = ReqPayload::SingleRef(42);
        assert!(d.has_payload_ref());
        assert_eq!(d.single_ref(), 42);

        d.set_multi_refs(vec![7, 8, 9]);
        assert!(d.has_payload_ref());
        assert_eq!(d.single_ref(), NOREF);

        let ptr_buf = d.set_read_buf(b"hello world".to_vec());
        assert!(!ptr_buf.is_null());
        assert!(!d.has_payload_ref());
        assert_eq!(d.read_buf_slice(5), b"hello");
        assert_eq!(d.read_buf_slice(999), b"hello world");
    }
}
