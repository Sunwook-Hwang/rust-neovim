//! Lua userdata and callback references for libuv handles.

use super::{
    CallbackSlot, HandleKind, LuaRef, LuvCtx, Method, NOREF, REFNIL, RawHandle, check_callable,
    error, register_functions, result,
};
use crate::ffi::{libc_ext as mem, luajit as lua};
use crate::lua::converter::State;
use crate::runtime_rs::uv::luv_handle as uv;
use core::{
    ffi::{CStr, c_void},
    ptr,
};

use super::REGISTRY;

#[repr(C)]
pub(super) struct HandleData {
    reference: LuaRef,
    callbacks: [LuaRef; 2],
    pub(super) ctx: *mut LuvCtx,
    pub(super) extra: *mut c_void,
    pub(super) extra_gc: Option<unsafe extern "C-unwind" fn(*mut c_void)>,
    // Lua can invoke __gc while the registry still owns the userdata.
    rooted_userdata: LuaRef,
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
}

#[inline(never)]
pub(super) unsafe fn alloc(l: *mut State, kind: HandleKind) -> RawHandle {
    // SAFETY: Lua owns the pointer-sized userdata; malloc provides libuv alignment.
    unsafe {
        let slot = lua::lua_newuserdata(l, size_of::<RawHandle>()).cast::<RawHandle>();
        let h = mem::malloc(uv::handle_size(kind as i32));
        if h.is_null() {
            lua::luaL_error(l, c"out of memory".as_ptr().cast());
        }
        slot.write(h);
        h
    }
}

pub(super) unsafe fn discard_uninitialized(l: *mut State, h: RawHandle) {
    // SAFETY: alloc left the matching unregistered userdata on top, with no libuv ownership.
    unsafe {
        mem::free(h);
        lua::lua_settop(l, -2);
    }
}

#[inline(never)]
pub(super) unsafe fn setup(
    l: *mut State,
    ctx: *mut LuvCtx,
    h: RawHandle,
    kind: HandleKind,
) -> *mut HandleData {
    // SAFETY: caller passes alloc's handle and matching top userdata; context outlives all handles.
    unsafe {
        let data = mem::malloc(size_of::<HandleData>()).cast::<HandleData>();
        if data.is_null() {
            lua::luaL_error(l, c"Can't allocate luv handle".as_ptr().cast());
        }
        lua::lua_getfield(l, REGISTRY, kind.metatable().as_ptr().cast());
        lua::lua_setmetatable(l, -2);
        lua::lua_pushvalue(l, -1);
        let reference = lua::luaL_ref(l, REGISTRY);
        data.write(HandleData {
            reference,
            callbacks: [NOREF; 2],
            ctx,
            extra: ptr::null_mut(),
            extra_gc: None,
            rooted_userdata: reference,
        });
        lua::lua_getfield(l, REGISTRY, c"LUV_HANDLES".as_ptr().cast());
        lua::lua_pushlightuserdata(l, data.cast());
        lua::lua_pushboolean(l, 1);
        lua::lua_rawset(l, -3);
        lua::lua_settop(l, -2);
        uv::set_handle_data(h, data.cast());
        data
    }
}

pub(super) unsafe fn data(h: RawHandle) -> *mut HandleData {
    // SAFETY: caller provides a live native handle previously initialized by libuv or setup.
    unsafe { uv::handle_data(h).cast() }
}

#[inline(never)]
pub(super) unsafe fn check_member(
    l: *mut State,
    index: i32,
    registry: &CStr,
    message: &CStr,
) -> RawHandle {
    // SAFETY: the registration table contains the accepted concrete pointer-userdata metatables.
    unsafe {
        let top = lua::lua_gettop(l);
        let absolute = if index < 0 { top + index + 1 } else { index };
        if lua::lua_type(l, absolute) == 7 && lua::lua_objlen(l, absolute) == size_of::<RawHandle>()
        {
            lua::lua_getfield(l, REGISTRY, registry.as_ptr().cast());
            if lua::lua_getmetatable(l, absolute) != 0 {
                lua::lua_rawget(l, -2);
                if lua::lua_toboolean(l, -1) != 0 {
                    lua::lua_settop(l, top);
                    let h = lua::lua_touserdata(l, absolute).cast::<RawHandle>().read();
                    if !h.is_null() && !data(h).is_null() {
                        return h;
                    }
                }
            }
            lua::lua_settop(l, top);
        }
        lua::luaL_argerror(l, index, message.as_ptr().cast());
        ptr::null_mut()
    }
}

pub(super) unsafe fn check(l: *mut State, index: i32) -> RawHandle {
    // SAFETY: membership is tested on the caller's live stack.
    unsafe { check_member(l, index, c"uv_handle", c"Expected uv_handle userdata") }
}

#[inline(never)]
pub(super) unsafe fn check_kind(l: *mut State, index: i32, kind: HandleKind) -> RawHandle {
    let name = kind.metatable();
    // SAFETY: luaL_checkudata validates the concrete metatable before we load the handle pointer.
    unsafe {
        let slot = lua::luaL_checkudata(l, index, name.as_ptr().cast());
        if lua::lua_objlen(l, index) == size_of::<RawHandle>() {
            let h = slot.cast::<RawHandle>().read();
            if !h.is_null() && uv::kind(h) == kind as i32 && !data(h).is_null() {
                return h;
            }
        }
        let msg = lua::lua_pushfstring(l, c"Expected %s_t".as_ptr().cast(), name.as_ptr());
        lua::luaL_argerror(l, index, msg);
        ptr::null_mut()
    }
}

#[inline(never)]
pub(super) unsafe fn set_callback(
    l: *mut State,
    data: *mut HandleData,
    slot: CallbackSlot,
    index: i32,
) {
    // SAFETY: data is live and both registry operations refer to this handle's VM.
    unsafe {
        check_callable(l, index);
        let id = slot as usize;
        lua::luaL_unref(l, REGISTRY, (*data).callbacks[id]);
        lua::lua_pushvalue(l, index);
        (*data).callbacks[id] = lua::luaL_ref(l, REGISTRY);
    }
}

#[inline(never)]
pub(super) unsafe fn call_callback(data: *mut HandleData, slot: CallbackSlot, nargs: i32) {
    // SAFETY: data remains rooted through the call and nargs arguments are already on ctx.state.
    unsafe {
        let ctx = (*data).ctx;
        let l = (*ctx).state;
        let reference = (*data).callbacks[slot as usize];
        if reference == NOREF {
            lua::lua_settop(l, -nargs - 1);
        } else {
            lua::lua_rawgeti(l, REGISTRY, reference);
            if nargs > 0 {
                lua::lua_insert(l, -1 - nargs);
            }
            ((*ctx).event_pcall.expect("initialized luv event hook"))(l, nargs, 0, 0);
        }
    }
}

pub(super) unsafe fn push_handle(l: *mut State, data: *mut HandleData) {
    // SAFETY: caller has identified the sidecar via LUV_HANDLES in this Lua registry.
    unsafe { lua::lua_rawgeti(l, REGISTRY, (*data).reference) };
}

pub(super) unsafe fn unref_handle(l: *mut State, data: *mut HandleData) {
    // SAFETY: these three references belong to this sidecar and are released after close.
    unsafe {
        lua::luaL_unref(l, REGISTRY, (*data).reference);
        (*data).reference = NOREF;
        for reference in &mut (*data).callbacks {
            lua::luaL_unref(l, REGISTRY, *reference);
            *reference = NOREF;
        }
    }
}

pub(super) unsafe extern "C-unwind" fn close_cb(h: RawHandle) {
    // SAFETY: libuv returns the same registered allocation; explicit close retains refs through the callback.
    unsafe {
        let data = data(h);
        if !data.is_null() {
            if (*data).reference > 0 {
                let l = (*(*data).ctx).state;
                call_callback(data, CallbackSlot::Close, 0);
                unref_handle(l, data);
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
            let l = (*(*data).ctx).state;
            if (*data).reference == REFNIL {
                // Early __gc leaves the userdata rooted, so methods can still close it.
                // Clear the slot as its native allocation is actually being freed.
                lua::lua_rawgeti(l, REGISTRY, (*data).rooted_userdata);
                if lua::lua_type(l, -1) == 7 && lua::lua_objlen(l, -1) == size_of::<RawHandle>() {
                    let slot = lua::lua_touserdata(l, -1).cast::<RawHandle>();
                    if slot.read() == h {
                        slot.write(ptr::null_mut());
                    }
                }
                lua::lua_settop(l, -2);
            }
            lua::lua_getfield(l, REGISTRY, c"LUV_HANDLES".as_ptr().cast());
            lua::lua_pushlightuserdata(l, data.cast());
            lua::lua_pushnil(l);
            lua::lua_rawset(l, -3);
            lua::lua_settop(l, -2);
            if let Some(gc) = (*data).extra_gc {
                gc((*data).extra);
            }
            mem::free(data.cast());
        }
        mem::free(h);
    }
}

unsafe extern "C-unwind" fn gc(l: *mut State) -> i32 {
    // SAFETY: concrete handle metatables install this finalizer on pointer-sized full userdata.
    unsafe {
        if lua::lua_type(l, 1) != 7 || lua::lua_objlen(l, 1) != size_of::<RawHandle>() {
            return 0;
        }
        let slot = lua::lua_touserdata(l, 1).cast::<RawHandle>();
        if slot.read().is_null() {
            return 0;
        }
        let h = check(l, 1);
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
        0
    }
}

unsafe extern "C-unwind" fn tostring(l: *mut State) -> i32 {
    // SAFETY: checked handle type has a static NUL-terminated libuv name, and %p takes the native pointer.
    unsafe {
        let h = check(l, 1);
        lua::lua_pushfstring(
            l,
            c"uv_%s_t: %p".as_ptr().cast(),
            uv::kind_name(uv::kind(h)),
            h,
        );
    }
    1
}

unsafe extern "C-unwind" fn close(l: *mut State) -> i32 {
    // SAFETY: check validates the handle; libuv retains it through close_cb using its userdata root.
    unsafe {
        let h = check(l, 1);
        if uv::handle_is_closing(h) != 0 {
            lua::luaL_error(l, c"handle %p is already closing".as_ptr().cast(), h);
        }
        if lua::lua_type(l, 2) > 0 {
            set_callback(l, data(h), CallbackSlot::Close, 2);
        }
        uv::close(h, close_cb);
    }
    0
}

macro_rules! predicate {
    ($name:ident, $query:ident) => {
        unsafe extern "C-unwind" fn $name(l: *mut State) -> i32 {
            // SAFETY: the query receives a validated native handle and writes no Lua-owned memory.
            unsafe {
                let status = uv::$query(check(l, 1));
                if status < 0 {
                    return error(l, status);
                }
                lua::lua_pushboolean(l, status);
            }
            1
        }
    };
}
predicate!(is_active, is_active);
predicate!(is_closing, handle_is_closing);
predicate!(has_ref, has_ref);

unsafe extern "C-unwind" fn add_ref(l: *mut State) -> i32 {
    // SAFETY: check validates the libuv handle before changing its loop reference.
    unsafe { uv::add_ref(check(l, 1)) };
    0
}

unsafe extern "C-unwind" fn unref(l: *mut State) -> i32 {
    // SAFETY: check validates the libuv handle before changing its loop reference.
    unsafe { uv::unref_handle(check(l, 1)) };
    0
}

unsafe fn buffer_size(l: *mut State, send: bool) -> i32 {
    // SAFETY: the native call writes to a local integer and uses a validated live handle.
    unsafe {
        let h = check(l, 1);
        let mut value = if lua::lua_type(l, 2) > 0 {
            lua::luaL_checkinteger(l, 2) as i32
        } else {
            0
        };
        let querying = value == 0;
        let status = uv::buffer_size(h, send, &mut value);
        if status >= 0 && querying {
            lua::lua_pushinteger(l, value as isize);
            1
        } else {
            result(l, status)
        }
    }
}

unsafe extern "C-unwind" fn send_buffer_size(l: *mut State) -> i32 {
    // SAFETY: the live caller stack supplies the handle and optional size.
    unsafe { buffer_size(l, true) }
}

unsafe extern "C-unwind" fn recv_buffer_size(l: *mut State) -> i32 {
    // SAFETY: the live caller stack supplies the handle and optional size.
    unsafe { buffer_size(l, false) }
}

unsafe extern "C-unwind" fn fileno(l: *mut State) -> i32 {
    // SAFETY: a checked handle remains rooted while libuv resolves its descriptor.
    unsafe {
        match uv::fileno(check(l, 1)) {
            Ok(fd) => {
                lua::lua_pushinteger(l, fd);
                1
            }
            Err(status) => error(l, status),
        }
    }
}

unsafe extern "C-unwind" fn get_type(l: *mut State) -> i32 {
    // SAFETY: the type query returns the tag and its static libuv name for a checked handle.
    unsafe {
        let kind = uv::kind(check(l, 1));
        lua::lua_pushstring(l, uv::kind_name(kind));
        lua::lua_pushinteger(l, kind as isize);
    }
    2
}

const METHODS: &[Method] = &[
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
pub(super) unsafe fn register_module(l: *mut State) {
    // SAFETY: the module table is on top of the live Lua stack.
    unsafe {
        register_functions(l, METHODS);
        register_functions(l, &[(c"handle_get_type", get_type)]);
    }
}

#[inline(never)]
pub(super) unsafe fn register_metatable(l: *mut State, kind: HandleKind, methods: &[Method]) {
    // SAFETY: the caller initializes registry.uv_handle before registration; all functions are static Lua callbacks.
    unsafe {
        lua::lua_getfield(l, REGISTRY, c"uv_handle".as_ptr().cast());
        if matches!(kind, HandleKind::Handle | HandleKind::Stream) {
            // luv replaces these abstract metatables' registry names with membership tables.
            // The original metatables survive only as keys in the handle set.
            lua::lua_createtable(l, 0, 3);
        } else {
            super::new_metatable(l, kind.metatable());
        }
        register_functions(l, &[(c"__tostring", tostring), (c"__gc", gc)]);
        lua::lua_createtable(l, 0, (methods.len() + METHODS.len() + 1) as i32);
        register_functions(l, methods);
        register_functions(l, METHODS);
        register_functions(l, &[(c"get_type", get_type)]);
        lua::lua_setfield(l, -2, c"__index".as_ptr().cast());
        lua::lua_pushboolean(l, 1);
        lua::lua_rawset(l, -3);
        lua::lua_settop(l, -2);
    }
}

#[cfg(test)]
pub(super) mod tests;
