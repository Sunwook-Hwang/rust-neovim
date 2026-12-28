//! Lua request userdata, registry roots, and the request methods.
//!
//! The userdata has the address and the number of a request, whose data is in `LIVE` until it is
//! detached. A callback finds it by the address that libuv gives it.

use super::native;
use super::request::{Done, Request};
use super::{Ctx, LuaRef, LuvCtx, LuvStack, NOREF, REGISTRY, ReqKind, SafeLuaFn, SafeMethod};
use core::ffi::{CStr, c_void};
use core::{
    cell::{Cell, RefCell},
    ptr,
};
use std::{collections::BTreeMap, rc::Rc};

const USERDATA: i32 = 7;
const UV_REQ: &CStr = c"uv_req";
const UV_FS_SCANDIR: &CStr = c"uv_fs_scandir";

/// What a request needs until its result is pushed.
pub(super) enum ReqPayload {
    None,
    SingleRef(LuaRef),
    MultiRef(Vec<LuaRef>),
    /// The second path of a request that has two.
    Destination(Vec<u8>),
    /// The number of entries that a readdir of the new directory reads.
    Entries(usize),
}

thread_local! {
    /// The requests of the loops of this thread that are not detached, by address.
    static LIVE: RefCell<BTreeMap<usize, Rc<ReqData>>> = const { RefCell::new(BTreeMap::new()) };
    static LAST_NUMBER: Cell<u64> = const { Cell::new(0) };
}

/// The content of a request userdata. A number is given once, an address is used again.
#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct Slot {
    raw: *mut c_void,
    number: u64,
}

impl Slot {
    pub(super) const EMPTY: Self = Self {
        raw: ptr::null_mut(),
        number: 0,
    };

    pub(super) fn is_empty(self) -> bool {
        self.raw.is_null()
    }

    /// The data of the request, unless it was detached.
    pub(super) fn data(self) -> Option<Rc<ReqData>> {
        LIVE.with_borrow(|live| live.get(&self.raw.addr()).cloned())
            .filter(|data| data.number == self.number)
    }
}

/// The state of a request.
pub(super) struct ReqData {
    pub(super) request: Request,
    number: u64,
    /// Of the userdata; `NOREF` when Lua does not see the request.
    pub(super) req_ref: LuaRef,
    pub(super) callback_ref: Cell<LuaRef>,
    payload: RefCell<ReqPayload>,
    ctx: Ctx,
}

impl ReqData {
    /// A request that no callback finds until `list` is called.
    pub(super) fn new(ctx: Ctx, kind: ReqKind, callback: LuaRef, req_ref: LuaRef) -> Rc<Self> {
        let number = LAST_NUMBER.get() + 1;
        LAST_NUMBER.set(number);
        Rc::new(Self {
            request: Request::new(kind),
            number,
            req_ref,
            callback_ref: Cell::new(callback),
            payload: RefCell::new(ReqPayload::None),
            ctx,
        })
    }

    /// Make this request one that callbacks and methods find, and return the content of its
    /// userdata.
    pub(super) fn list(self: &Rc<Self>) -> Slot {
        let raw = self.request.native().as_ptr();
        LIVE.with_borrow_mut(|live| live.insert(raw.addr(), Rc::clone(self)));
        Slot {
            raw,
            number: self.number,
        }
    }

    /// The data of a request that libuv is done with, unless it was detached.
    pub(super) fn finished(done: &Done<'_>) -> Option<Rc<ReqData>> {
        let data = LIVE.with_borrow(|live| live.get(&done.address()).cloned())?;
        data.request.finish(done);
        Some(data)
    }

    pub(super) fn ctx(&self) -> LuvCtx<'static> {
        self.ctx.get()
    }

    /// The Lua state that runs the callback.
    pub(super) fn stack(&self) -> LuvStack<'static> {
        self.ctx().state
    }

    /// Invalidate the request's methods.
    pub(super) fn detach(&self) {
        let address = self.request.native().as_ptr().addr();
        let listed = LIVE.with_borrow_mut(|live| live.remove(&address));
        drop(listed);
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
            ReqPayload::None | ReqPayload::Destination(_) | ReqPayload::Entries(_) => {}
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

    pub(super) fn set_payload(&self, payload: ReqPayload) {
        self.payload.replace(payload);
    }

    pub(super) fn destination(&self) -> Option<Vec<u8>> {
        match &*self.payload.borrow() {
            ReqPayload::Destination(path) => Some(path.clone()),
            _ => None,
        }
    }

    pub(super) fn entry_count(&self) -> usize {
        match *self.payload.borrow() {
            ReqPayload::Entries(count) => count,
            _ => 0,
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

/// Push the userdata of a new request that has `callback`.
#[inline(never)]
pub(super) fn alloc(s: LuvStack, kind: ReqKind, callback: LuaRef) -> Rc<ReqData> {
    let ctx = super::context(s);
    s.inner().push_copy_userdata(Slot::EMPTY);
    s.get_registry_field(UV_REQ);
    s.set_metatable(-2);
    s.push_value(-1);
    let req_ref = s.ref_registry();
    // From here on nothing raises an error.
    let data = ReqData::new(ctx, kind, callback, req_ref);
    s.inner().write_copy_userdata(-1, data.list());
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

/// The content of the scandir wrapper at `index`; none for another value.
pub(super) fn scandir_slot(s: LuvStack, index: i32) -> Option<Slot> {
    if s.type_at(index) != USERDATA || !s.inner().get_metatable(index) {
        return None;
    }
    s.get_registry_field(UV_FS_SCANDIR);
    let is_scandir = s.inner().raw_equal(-1, -2);
    s.pop(2);
    is_scandir
        .then(|| s.inner().read_copy_userdata(index))
        .flatten()
}

/// The content of the request userdata at `index`.
pub(super) fn request_slot(s: LuvStack, index: i32) -> Option<Slot> {
    let _ = s.inner().check_udata(index, UV_REQ);
    s.inner().read_copy_userdata(index)
}

/// The live request at `index`.
pub(super) fn check(s: LuvStack, index: i32) -> Rc<ReqData> {
    let slot = scandir_slot(s, index).or_else(|| request_slot(s, index));
    slot.and_then(Slot::data)
        .unwrap_or_else(|| s.arg_error(index, c"Expected uv_req_t"))
}

fn kind_of(s: LuvStack, index: i32) -> (*mut c_void, i32) {
    let data = check(s, index);
    let req = data.request.native();
    (req.as_ptr(), native::uv_req_get_type(req))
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
    let status = native::uv_cancel(check(s, 1).request.native());
    s.push_result(status)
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
    use super::{Ctx, NOREF, ReqData, ReqKind, ReqPayload, Slot};
    use core::ptr;
    use std::rc::Rc;

    fn empty_req_data() -> Rc<ReqData> {
        ReqData::new(Ctx(ptr::null_mut()), ReqKind::Write, NOREF, NOREF)
    }

    #[test]
    fn a_userdata_finds_its_request_until_it_is_detached() {
        assert!(Slot::EMPTY.data().is_none());
        let (first, second) = (empty_req_data(), empty_req_data());
        let (slot, other) = (first.list(), second.list());
        assert!(slot.data().is_some_and(|data| Rc::ptr_eq(&data, &first)));
        let stale = Slot {
            raw: slot.raw,
            ..other
        };
        assert!(stale.data().is_none());
        first.detach();
        assert!(slot.data().is_none() && other.data().is_some());
        second.detach();
    }

    #[test]
    fn req_payload_invariants() {
        let d = empty_req_data();
        assert_eq!(d.single_ref(), NOREF);
        d.set_payload(ReqPayload::SingleRef(42));
        assert_eq!(d.single_ref(), 42);
        d.set_multi_refs(vec![7, 8, 9]);
        assert_eq!(d.single_ref(), NOREF);
        d.set_payload(ReqPayload::Destination(b"to".to_vec()));
        assert_eq!(d.destination().as_deref(), Some(&b"to"[..]));
        assert_eq!(d.entry_count(), 0);
    }
}
