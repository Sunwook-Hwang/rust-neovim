//! Lua request userdata, registry roots, and the request methods.

use super::{LuaRef, LuvCtx, LuvStack, NOREF, REGISTRY, RawReq, ReqKind, SafeLuaFn, SafeMethod};
use crate::ffi::{libc_ext, luajit as lua};
use crate::lua::converter::State;
use crate::runtime_rs::uv::luv_req as native;
use core::ffi::{CStr, c_void};
use core::{mem, ptr};

const USERDATA: i32 = 7;
const UV_REQ: &CStr = c"uv_req";
const UV_FS_SCANDIR: &CStr = c"uv_fs_scandir";

pub(super) const MULTIREF: LuaRef = -0x1234;

#[repr(C)]
pub(super) struct ReqData {
    pub(super) req_ref: LuaRef,
    pub(super) callback_ref: LuaRef,
    pub(super) data_ref: LuaRef,
    pub(super) ctx: *mut LuvCtx,
    // Owned libc allocation. With MULTIREF, it contains refs terminated by NOREF.
    pub(super) data: *mut c_void,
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
/// `l` and `ctx` belong to the same live VM. `callback` is NOREF or an owned
/// registry reference from that VM. The request metatable is registered.
#[inline(never)]
pub(super) unsafe fn alloc(
    l: *mut State,
    ctx: *mut LuvCtx,
    kind: ReqKind,
    callback: LuaRef,
) -> RawReq {
    // SAFETY: the caller provides the owning VM and libuv reports the concrete request size.
    // Ordinary luv requests use LuaJIT userdata as their aligned native allocation.
    unsafe {
        let req = lua::lua_newuserdata(l, native::size(kind as i32));
        lua::lua_getfield(l, REGISTRY, UV_REQ.as_ptr().cast());
        lua::lua_setmetatable(l, -2);
        lua::lua_pushvalue(l, -1);
        let req_ref = lua::luaL_ref(l, REGISTRY);

        let data = libc_ext::malloc(mem::size_of::<ReqData>()).cast::<ReqData>();
        if data.is_null() {
            lua::luaL_unref(l, REGISTRY, req_ref);
            lua::luaL_unref(l, REGISTRY, callback);
            lua::luaL_error(l, c"Problem allocating luv request".as_ptr().cast());
            return ptr::null_mut();
        }
        data.write(ReqData {
            req_ref,
            callback_ref: callback,
            data_ref: NOREF,
            ctx,
            data: ptr::null_mut(),
        });
        native::set_data(req, data.cast());
        req
    }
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

/// # Safety
/// `data` is live and belongs to `l`. Its payload reference is NOREF. `index`
/// identifies the value to retain in the VM's registry.
pub(super) unsafe fn root_data(l: *mut State, data: *mut ReqData, index: i32) {
    // SAFETY: the caller provides the owning VM, metadata, and source value.
    unsafe {
        lua::lua_pushvalue(l, index);
        (*data).data_ref = lua::luaL_ref(l, REGISTRY);
    }
}

/// Consume `nargs` arguments through the configured protected callback hook.
///
/// # Safety
/// `l` is the context's callback state with `nargs` arguments at the stack top.
/// `data` and its context are live and the context has an event hook.
#[inline(never)]
pub(super) unsafe fn fulfill(l: *mut State, data: *mut ReqData, nargs: i32) {
    // SAFETY: callers push the arguments and hold the metadata's roots through this call.
    unsafe {
        let callback = (*data).callback_ref;
        if callback == NOREF {
            lua::lua_settop(l, -nargs - 1);
            return;
        }

        lua::lua_rawgeti(l, REGISTRY, callback);
        if nargs != 0 {
            lua::lua_insert(l, -nargs - 1);
        }
        let pcall = (*(*data).ctx)
            .event_pcall
            .expect("initialized luv callback hook");
        pcall(l, nargs, 0, 0);
    }
}

/// # Safety
/// The caller owns `data`, which came from `alloc` in the VM for `l`. The
/// native request will no longer expose or use this metadata or its payload.
#[inline(never)]
pub(super) unsafe fn cleanup(l: *mut State, data: *mut ReqData) {
    // SAFETY: the caller owns the now-detached metadata and all its registry and libc allocations.
    unsafe {
        let ReqData {
            req_ref,
            callback_ref,
            data_ref,
            data: payload,
            ..
        } = data.read();
        lua::luaL_unref(l, REGISTRY, req_ref);
        lua::luaL_unref(l, REGISTRY, callback_ref);
        if data_ref == MULTIREF {
            let mut refs = payload.cast::<LuaRef>();
            loop {
                let reference = refs.read();
                if reference == NOREF {
                    break;
                }
                lua::luaL_unref(l, REGISTRY, reference);
                refs = refs.add(1);
            }
        } else {
            lua::luaL_unref(l, REGISTRY, data_ref);
        }
        libc_ext::free(payload);
        libc_ext::free(data.cast());
    }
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
