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
    FUNCTION, LuaRef, LuvStack, NOREF, REGISTRY, ReqKind, SafeMethod, context,
    hooks::{NO_EXIT, WorkerVm},
};

static WORK_POOL_KEY: u8 = 0;

const WORK_CTX_MT: &core::ffi::CStr = c"luv_work_ctx";
const WORK_POOL_MT: &core::ffi::CStr = c"luv_work_pool";

pub(super) const FUNCTIONS: &[SafeMethod] =
    &[(c"new_work", luv_new_work), (c"queue_work", luv_queue_work)];

/// Register `luv_work_ctx` metatable and module functions.
pub(super) fn register(s: LuvStack) {
    register_pool(s);
    s.new_metatable(WORK_CTX_MT);
    s.register_safe_functions(&[
        (c"__gc", luv_work_ctx_gc),
        (c"__tostring", luv_work_ctx_tostring),
    ]);
    s.create_table(0, 1);
    s.register_safe_functions(&[(c"queue", luv_queue_work)]);
    s.set_field(-2, c"__index");
    s.pop(1);
    s.register_safe_functions(FUNCTIONS);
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

type PoolOwner = Arc<WorkerPool>;

fn pool_gc(s: LuvStack) -> i32 {
    drop(s.inner().take_boxed::<PoolOwner>(1, WORK_POOL_MT));
    0
}

fn pool_key() -> *mut c_void {
    (&raw const WORK_POOL_KEY).cast_mut().cast()
}

fn register_pool(s: LuvStack) {
    let lua = s.inner();
    if lua.new_metatable(WORK_POOL_MT) {
        s.register_safe_functions(&[(c"__gc", pool_gc)]);
    }
    lua.pop(1);
    lua.push_lightuserdata(pool_key());
    lua.push_boxed(Arc::new(WorkerPool::default()), WORK_POOL_MT);
    lua.raw_set(REGISTRY);
}

fn pool_for(s: LuvStack) -> Option<Arc<WorkerPool>> {
    let lua = s.inner();
    lua.push_lightuserdata(pool_key());
    lua.raw_get(REGISTRY);
    let owned = if lua.type_at(-1) == 7 {
        lua.with_boxed_mut::<PoolOwner, _>(-1, WORK_POOL_MT, |pool| Arc::clone(pool))
    } else {
        None
    };
    lua.pop(1);
    owned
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
pub(super) fn dump_lua_function(s: LuvStack, index: i32) -> Result<Vec<u8>, ()> {
    if s.is_string(index) {
        return Ok(s.bytes_at(index).to_vec());
    }
    s.check_type(index, 6);
    s.push_value(index);
    let mut bytes = Vec::new();
    // SAFETY: `s.raw()` is a live Lua state with a validated Lua function on top of the stack.
    let ret = unsafe { luajit::lua_dump(s.raw(), dump_writer, (&raw mut bytes).cast()) };
    s.pop(1);
    if ret != 0 {
        return Err(());
    }
    Ok(bytes)
}

fn luv_work_ctx_tostring(s: LuvStack) -> i32 {
    let ud = s.inner().check_udata(1, WORK_CTX_MT);
    let formatted = format!("luv_work_ctx_t: {ud:p}");
    s.push_bytes(formatted.as_bytes());
    1
}

fn luv_work_ctx_gc(s: LuvStack) -> i32 {
    if let Some(boxed) = s.inner().take_boxed::<WorkCtx>(1, WORK_CTX_MT)
        && boxed.after_cb != NOREF
    {
        s.inner().unref_registry(REGISTRY, boxed.after_cb);
    }
    0
}

fn luv_new_work(s: LuvStack) -> i32 {
    let Ok(code) = dump_lua_function(s, 1) else {
        s.arg_error(1, c"failed to dump work function");
    };
    s.check_type(2, FUNCTION);
    s.push_value(2);
    let after_cb = s.ref_registry();
    s.inner().push_boxed(
        WorkCtx {
            code: Arc::new(code),
            after_cb,
        },
        WORK_CTX_MT,
    );
    1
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
        clear_pushed_userdata(LuvStack::from_raw(l), &cloned);
        drop(cloned);
        match captured {
            Some(Ok(values)) => payload.rets = values.args,
            Some(Err((kind, position))) => raise_arg_error(LuvStack::from_raw(l), kind, position),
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
            clear_pushed_userdata(LuvStack::from_raw(l), &cloned);
        }
        release_parent_refs(LuvStack::from_raw(l), &payload.arg_refs);
        if payload.work_ctx_ref != NOREF {
            luajit::luaL_unref(l, REGISTRY, payload.work_ctx_ref);
        }
    }
}

fn luv_queue_work(s: LuvStack) -> i32 {
    let Some((code, after_cb)) = s
        .inner()
        .with_boxed_mut::<WorkCtx, _>(1, WORK_CTX_MT, |wc| (Arc::clone(&wc.code), wc.after_cb))
    else {
        return s.push_error(-libc::EINVAL);
    };
    let top = s.get_top();
    let l = s.raw();
    // SAFETY: `l` is a live Lua state; `capture_args` reads args `2..=top` and `uv_queue_work`
    // owns `raw_req` + `payload` until `after_work_cb`.
    unsafe {
        let ctx = context(l);
        let captured = match capture_args(l, 2, top, true) {
            Ok(values) => values,
            Err((kind, position)) => raise_arg_error(s, kind, position),
        };
        let Some(pool) = pool_for(s) else {
            release_parent_refs(s, &captured.parent_refs);
            return s.push_error(-libc::EINVAL);
        };
        let raw_req = libc_ext::malloc(libuv::uv_req_size(ReqKind::Work as i32));
        if raw_req.is_null() {
            release_parent_refs(s, &captured.parent_refs);
            return s.push_error(-libc::ENOMEM);
        }
        s.push_value(1);
        let work_ctx_ref = s.ref_registry();
        let payload = Box::into_raw(Box::new(WorkPayload {
            pool,
            code,
            after_cb,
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
            release_parent_refs(s, &reclaimed.arg_refs);
            if reclaimed.work_ctx_ref != NOREF {
                s.inner().unref_registry(REGISTRY, reclaimed.work_ctx_ref);
            }
            libc_ext::free(raw_req);
            return s.push_error(ret);
        }
        s.push_bool(true);
        1
    }
}
