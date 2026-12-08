//! Rust `luv` libuv thread-pool work queue (`uv.new_work`, `uv.queue_work`).

use super::posix as libc;
use core::ffi::c_void;
use core::ptr;
use std::sync::{Arc, Mutex};

use crate::ffi::{libc_ext, libuv, luajit};
use crate::lua::converter::State;

use super::thread_arg::{
    ThreadArg, capture_args, clear_pushed_userdata, push_args, raise_arg_error, release_parent_refs,
};
use super::{
    FUNCTION, LuaRef, LuvStack, Method, NOREF, REGISTRY, ReqKind, context,
    hooks::{NO_EXIT, WorkerVm},
};

static WORK_POOL_KEY: u8 = 0;

const WORK_CTX_MT: &core::ffi::CStr = c"luv_work_ctx";

pub(super) const FUNCTIONS: &[Method] =
    &[(c"new_work", luv_new_work), (c"queue_work", luv_queue_work)];

/// Register `luv_work_ctx` metatable and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        register_pool(l);
        super::LuvStack::from_raw(l).new_metatable(WORK_CTX_MT);
        luajit::lua_pushcclosure(l, luv_work_ctx_gc, 0);
        luajit::lua_setfield(l, -2, c"__gc".as_ptr().cast());
        luajit::lua_pushcclosure(l, luv_work_ctx_tostring, 0);
        luajit::lua_setfield(l, -2, c"__tostring".as_ptr().cast());
        luajit::lua_createtable(l, 0, 1);
        luajit::lua_pushcclosure(l, luv_queue_work, 0);
        luajit::lua_setfield(l, -2, c"queue".as_ptr().cast());
        luajit::lua_setfield(l, -2, c"__index".as_ptr().cast());
        luajit::lua_settop(l, -2);
        super::register_functions(l, FUNCTIONS);
    }
}

#[derive(Default)]
struct WorkerPool(Mutex<Vec<(usize, WorkerVm)>>);

impl WorkerPool {
    fn state(&self) -> Option<*mut State> {
        let thread = crate::runtime_rs::uv::native::thread::uv_thread_self();
        let cached = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .find(|(owner, _)| *owner == thread)
            .map(|(_, vm)| vm.state());
        if cached.is_some() {
            return cached;
        }

        let vm = WorkerVm::acquire()?;
        let state = vm.state();
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((thread, vm));
        Some(state)
    }
}

type PoolOwner = Option<Arc<WorkerPool>>;

unsafe extern "C-unwind" fn pool_gc(l: *mut State) -> i32 {
    // SAFETY: The module-installed finalizer receives its registry userdata.
    unsafe {
        let pool = luajit::lua_touserdata(l, 1).cast::<PoolOwner>();
        drop((*pool).take());
    }
    0
}

fn pool_key() -> *mut c_void {
    (&raw const WORK_POOL_KEY).cast_mut().cast()
}

unsafe fn register_pool(l: *mut State) {
    // SAFETY: The live Lua registry provides aligned storage and owns the Arc.
    unsafe {
        luajit::lua_pushlightuserdata(l, pool_key());
        let pool = luajit::lua_newuserdata(l, size_of::<PoolOwner>()).cast::<PoolOwner>();
        pool.write(Some(Arc::new(WorkerPool::default())));
        luajit::lua_createtable(l, 0, 1);
        super::register_functions(l, &[(c"__gc", pool_gc)]);
        luajit::lua_setmetatable(l, -2);
        luajit::lua_rawset(l, REGISTRY);
    }
}

unsafe fn pool_for(l: *mut State) -> Option<Arc<WorkerPool>> {
    // SAFETY: This module initialized and rooted the owner at the private registry key.
    unsafe {
        luajit::lua_pushlightuserdata(l, pool_key());
        luajit::lua_rawget(l, REGISTRY);
        let pool = luajit::lua_touserdata(l, -1).cast::<PoolOwner>();
        let owned = pool.as_ref().and_then(|owner| owner.clone());
        luajit::lua_settop(l, -2);
        owned
    }
}

struct WorkCtx {
    code: Arc<Vec<u8>>,
    after_cb: LuaRef,
}

struct WorkPayload {
    pool: Arc<WorkerPool>,
    code: Arc<Vec<u8>>,
    after_cb: LuaRef,
    args: Vec<ThreadArg>,
    arg_refs: Vec<LuaRef>,
    rets: Vec<ThreadArg>,
    owner_ctx: *mut super::LuvCtx,
    work_ctx_ref: LuaRef,
}

// SAFETY: `owner_ctx` is only dereferenced on the owning event-loop thread in `after_work_cb`.
unsafe impl Send for WorkPayload {}

unsafe extern "C" fn dump_writer(
    _l: *mut State,
    p: *const c_void,
    sz: usize,
    ud: *mut c_void,
) -> i32 {
    // SAFETY: `ud` is `&mut Vec<u8>` owned by `dump_lua_function`; `p` is valid for `sz` bytes.
    unsafe {
        let buf = &mut *ud.cast::<Vec<u8>>();
        if sz > 0 && !p.is_null() {
            buf.extend_from_slice(core::slice::from_raw_parts(p.cast::<u8>(), sz));
        }
    }
    0
}

/// Dump the Lua function at `index` into bytecode bytes.
///
/// # Safety
/// `l` must be a valid Lua state with a Lua function at `index`.
pub(super) unsafe fn dump_lua_function(l: *mut State, index: i32) -> Result<Vec<u8>, ()> {
    // SAFETY: `l` is a valid Lua state; `lua_pushvalue` puts the function on top for `lua_dump`.
    unsafe {
        if luajit::lua_isstring(l, index) != 0 {
            let mut size = 0;
            let data = luajit::lua_tolstring(l, index, &mut size);
            return Ok(core::slice::from_raw_parts(data, size).to_vec());
        }
        luajit::luaL_checktype(l, index, 6);
        luajit::lua_pushvalue(l, index);
        let mut bytes = Vec::new();
        let ret = luajit::lua_dump(l, dump_writer, (&raw mut bytes).cast());
        luajit::lua_settop(l, -2);
        if ret != 0 {
            return Err(());
        }
        Ok(bytes)
    }
}

unsafe extern "C-unwind" fn luv_work_ctx_tostring(l: *mut State) -> i32 {
    // SAFETY: Lua checks the userdata whose address is formatted as an opaque pointer.
    unsafe {
        let ud = luajit::luaL_checkudata(l, 1, WORK_CTX_MT.as_ptr().cast());
        luajit::lua_pushfstring(l, c"luv_work_ctx_t: %p".as_ptr().cast(), ud);
    }
    1
}

unsafe extern "C-unwind" fn luv_work_ctx_gc(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with a `luv_work_ctx` userdata at index 1.
    unsafe {
        let ud = luajit::luaL_checkudata(l, 1, WORK_CTX_MT.as_ptr().cast()).cast::<*mut WorkCtx>();
        if !(*ud).is_null() {
            let boxed = Box::from_raw(*ud);
            *ud = ptr::null_mut();
            if boxed.after_cb != NOREF {
                luajit::luaL_unref(l, REGISTRY, boxed.after_cb);
            }
        }
        0
    }
}

unsafe extern "C-unwind" fn luv_new_work(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; arg 1 is worker fn, arg 2 is after-work fn.
    unsafe {
        let Ok(code) = dump_lua_function(l, 1) else {
            luajit::luaL_argerror(l, 1, c"failed to dump work function".as_ptr().cast());
            return 0;
        };
        luajit::luaL_checktype(l, 2, FUNCTION);
        luajit::lua_pushvalue(l, 2);
        let after_cb = luajit::luaL_ref(l, REGISTRY);

        let ud =
            luajit::lua_newuserdata(l, core::mem::size_of::<*mut WorkCtx>()).cast::<*mut WorkCtx>();
        let ctx = Box::into_raw(Box::new(WorkCtx {
            code: Arc::new(code),
            after_cb,
        }));
        ud.write(ctx);
        luajit::lua_getfield(l, REGISTRY, WORK_CTX_MT.as_ptr().cast());
        luajit::lua_setmetatable(l, -2);
        1
    }
}

unsafe extern "C-unwind" fn work_call(l: *mut State) -> i32 {
    // SAFETY: The protected wrapper supplies the still-owned request, and Lua
    // executes in the VM assigned exclusively to this libuv worker thread.
    unsafe {
        let request = luajit::lua_touserdata(l, 1);
        let payload = &mut *libuv::uv_req_get_data(request).cast::<WorkPayload>();
        luajit::lua_settop(l, 0);

        let code = &payload.code;
        luajit::lua_pushlstring(l, code.as_ptr(), code.len());
        luajit::lua_rawget(l, REGISTRY);
        if luajit::lua_type(l, -1) != FUNCTION {
            luajit::lua_settop(l, -2);
            if luajit::luaL_loadbuffer(l, code.as_ptr(), code.len(), c"=pool".as_ptr().cast()) != 0
            {
                let message = luajit::lua_tolstring(l, -1, ptr::null_mut());
                libc_ext::fprintf(
                    libc_ext::stderr,
                    c"Uncaught Error in work callback: %s\n".as_ptr().cast(),
                    message,
                );
                return luajit::lua_error(l);
            }
            luajit::lua_pushlstring(l, code.as_ptr(), code.len());
            luajit::lua_pushvalue(l, -2);
            luajit::lua_rawset(l, REGISTRY);
        }

        let (nargs, cloned) = push_args(l, &payload.args);
        let vm_ctx = context(l);
        let completed = (*vm_ctx)
            .thread_pcall
            .is_some_and(|pcall| pcall(l, nargs, -1, NO_EXIT) >= 0);
        let captured = completed.then(|| capture_args(l, 1, luajit::lua_gettop(l), false));
        clear_pushed_userdata(l, &cloned);
        drop(cloned);
        match captured {
            Some(Ok(values)) => payload.rets = values.args,
            Some(Err((kind, position))) => return raise_arg_error(l, kind, position),
            None => {}
        }
    }
    0
}

unsafe extern "C" fn work_worker_cb(raw_req: *mut c_void) {
    // SAFETY: The queued request roots the pool and its payload until completion.
    // Lua errors are handled by the worker VM's protected C-call hook.
    unsafe {
        let payload = libuv::uv_req_get_data(raw_req).cast::<WorkPayload>();
        if payload.is_null() {
            return;
        }
        if let Some(l) = (*payload).pool.state() {
            let ctx = context(l);
            if let Some(pcall) = (*ctx).thread_cpcall {
                pcall(l, work_call, raw_req, NO_EXIT);
            }
        }
    }
}

unsafe extern "C" fn after_work_cb(raw_req: *mut c_void, _status: i32) {
    // SAFETY: Called on the owning event-loop thread; `Box<WorkPayload>` and `raw_req` are freed here.
    unsafe {
        let payload_ptr = libuv::uv_req_get_data(raw_req).cast::<WorkPayload>();
        libc_ext::free(raw_req);
        if payload_ptr.is_null() {
            return;
        }
        let payload = Box::from_raw(payload_ptr);
        let l = (*payload.owner_ctx).state;
        if payload.after_cb != NOREF {
            luajit::lua_rawgeti(l, REGISTRY, payload.after_cb);
            let (nrets, cloned) = push_args(l, &payload.rets);
            if let Some(pcall) = (*payload.owner_ctx).event_pcall {
                pcall(l, nrets, 0, 0);
            }
            clear_pushed_userdata(l, &cloned);
        }
        release_parent_refs(l, &payload.arg_refs);
        if payload.work_ctx_ref != NOREF {
            luajit::luaL_unref(l, REGISTRY, payload.work_ctx_ref);
        }
    }
}

unsafe extern "C-unwind" fn luv_queue_work(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with `luv_work_ctx` at index 1.
    unsafe {
        let ctx = context(l);
        let ud = luajit::luaL_checkudata(l, 1, WORK_CTX_MT.as_ptr().cast()).cast::<*mut WorkCtx>();
        if (*ud).is_null() {
            return LuvStack::from_raw(l).push_error(-libc::EINVAL);
        }
        let work_ctx = &**ud;
        let top = luajit::lua_gettop(l);
        let captured = match capture_args(l, 2, top, true) {
            Ok(values) => values,
            Err((kind, position)) => return raise_arg_error(l, kind, position),
        };
        let Some(pool) = pool_for(l) else {
            release_parent_refs(l, &captured.parent_refs);
            return LuvStack::from_raw(l).push_error(-libc::EINVAL);
        };
        let raw_req = libc_ext::malloc(libuv::uv_req_size(ReqKind::Work as i32));
        if raw_req.is_null() {
            release_parent_refs(l, &captured.parent_refs);
            return LuvStack::from_raw(l).push_error(-libc::ENOMEM);
        }
        luajit::lua_pushvalue(l, 1);
        let work_ctx_ref = luajit::luaL_ref(l, REGISTRY);
        let payload = Box::into_raw(Box::new(WorkPayload {
            pool,
            code: Arc::clone(&work_ctx.code),
            after_cb: work_ctx.after_cb,
            args: captured.args,
            arg_refs: captured.parent_refs,
            rets: Vec::new(),
            owner_ctx: ctx,
            work_ctx_ref,
        }));
        libuv::uv_req_set_data(raw_req, payload.cast());
        let ret = libuv::uv_queue_work((*ctx).loop_, raw_req, work_worker_cb, after_work_cb);
        if ret < 0 {
            let reclaimed = Box::from_raw(payload);
            release_parent_refs(l, &reclaimed.arg_refs);
            if reclaimed.work_ctx_ref != NOREF {
                luajit::luaL_unref(l, REGISTRY, reclaimed.work_ctx_ref);
            }
            libc_ext::free(raw_req);
            return LuvStack::from_raw(l).push_error(ret);
        }
        luajit::lua_pushboolean(l, 1);
        1
    }
}
