//! Lua request userdata, registry roots, and the request methods.

use super::{
    LuaFn, LuaRef, LuvCtx, Method, NOREF, REGISTRY, RawReq, ReqKind, check_callable,
    register_functions, result,
};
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

/// # Safety
/// `l` is a live Lua state. `index` identifies the optional callback argument.
#[inline(never)]
pub(super) unsafe fn continuation(l: *mut State, index: i32) -> LuaRef {
    // SAFETY: the caller provides a live Lua stack, and Lua accepts an absent argument.
    unsafe {
        if lua::lua_type(l, index) <= 0 {
            return NOREF;
        }
        check_callable(l, index);
        lua::lua_pushvalue(l, index);
        lua::luaL_ref(l, REGISTRY)
    }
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

/// # Safety
/// `l` is a live Lua state. The luv metatables belong to the VM's request userdata.
unsafe fn check(l: *mut State, index: i32) -> RawReq {
    // SAFETY: both paths check the metatable and the size before reading userdata
    // storage. luv owns the initialized request represented by that userdata.
    unsafe {
        if lua::lua_type(l, index) == USERDATA && lua::lua_getmetatable(l, index) != 0 {
            lua::lua_getfield(l, REGISTRY, UV_FS_SCANDIR.as_ptr().cast());
            let is_scandir = lua::lua_rawequal(l, -1, -2) != 0;
            lua::lua_settop(l, -3);
            if is_scandir {
                if lua::lua_objlen(l, index) == mem::size_of::<RawReq>() {
                    let req = lua::lua_touserdata(l, index).cast::<RawReq>().read();
                    if !req.is_null() {
                        return req;
                    }
                }
                lua::luaL_argerror(l, index, c"Expected uv_req_t".as_ptr().cast());
                return ptr::null_mut();
            }
        }

        let req = lua::luaL_checkudata(l, index, UV_REQ.as_ptr().cast());
        if lua::lua_objlen(l, index) < native::size(ReqKind::Req as i32) || data(req).is_null() {
            lua::luaL_argerror(l, index, c"Expected uv_req_t".as_ptr().cast());
        }
        req
    }
}

unsafe extern "C-unwind" fn tostring(l: *mut State) -> i32 {
    // SAFETY: Lua supplies a live state and check validates the request argument.
    unsafe {
        let req = check(l, 1);
        let name = native::kind_name(native::kind(req));
        if name.is_null() {
            lua::lua_pushfstring(l, c"uv_req_t: %p".as_ptr().cast(), req);
        } else {
            lua::lua_pushfstring(l, c"uv_%s_t: %p".as_ptr().cast(), name, req);
        }
        1
    }
}

pub(super) unsafe extern "C-unwind" fn cancel(l: *mut State) -> i32 {
    // SAFETY: Lua supplies a live state and check validates the request argument.
    // The native completion still owns cancellation cleanup.
    unsafe { result(l, native::cancel(check(l, 1))) }
}

pub(super) unsafe extern "C-unwind" fn get_type(l: *mut State) -> i32 {
    // SAFETY: Lua supplies a live state and check validates the request argument.
    unsafe {
        let kind = native::kind(check(l, 1));
        lua::lua_pushstring(l, native::kind_name(kind));
        lua::lua_pushinteger(l, kind as isize);
        2
    }
}

#[cfg(reovim_libuv_1_53)]
pub(super) unsafe extern "C-unwind" fn nwritten(l: *mut State) -> i32 {
    // SAFETY: The live Lua stack supplies a checked request. Its kind gates access
    // to the write-request fields in libuv.
    unsafe {
        let req = check(l, 1);
        if native::kind(req) != ReqKind::Write as i32 {
            return lua::luaL_argerror(l, 1, c"Expected uv_write_t".as_ptr().cast());
        }
        lua::lua_pushinteger(l, native::nwritten(req) as isize);
    }
    1
}

/// # Safety
/// `l` is a live Lua state. `scandir_gc` finalizes a luv scandir wrapper.
pub(super) unsafe fn register_metatables(l: *mut State, scandir_gc: LuaFn) {
    const METHODS: &[Method] = &[
        (c"cancel", cancel),
        (c"get_type", get_type),
        #[cfg(reovim_libuv_1_53)]
        (c"nwritten", nwritten),
    ];

    // SAFETY: the caller provides a live Lua state and the scandir finalizer uses the C-unwind ABI.
    unsafe {
        for (name, gc) in [(UV_REQ, None), (UV_FS_SCANDIR, Some(scandir_gc))] {
            super::new_metatable(l, name);
            lua::lua_pushcclosure(l, tostring, 0);
            lua::lua_setfield(l, -2, c"__tostring".as_ptr().cast());
            lua::lua_createtable(l, 0, METHODS.len() as i32);
            register_functions(l, METHODS);
            lua::lua_setfield(l, -2, c"__index".as_ptr().cast());
            if let Some(gc) = gc {
                lua::lua_pushcclosure(l, gc, 0);
                lua::lua_setfield(l, -2, c"__gc".as_ptr().cast());
            }
            lua::lua_settop(l, -2);
        }
    }
}
