//! Rust `luv` libuv thread-pool work queue (`uv.new_work`, `uv.queue_work`).

use super::posix as libc;
use core::cell::RefCell;
use core::ffi::c_void;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::native::{self as uv, Done, Req};
use super::request::Request;
use super::thread_arg::{
    ThreadArg, capture_args, clear_pushed_userdata, push_args, raise_arg_error, release_parent_refs,
};
use super::{
    FUNCTION, LuaRef, LuvStack, NOREF, REGISTRY, ReqKind, SafeMethod, context,
    hooks::{NO_EXIT, WorkerVm},
};
use crate::lua::stack::LuaStack;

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
struct WorkerPool(Mutex<Vec<(usize, Arc<Mutex<WorkerVm>>)>>);

impl WorkerPool {
    fn vm(&self) -> Option<Arc<Mutex<WorkerVm>>> {
        let thread = crate::runtime_rs::uv::native::thread::uv_thread_self();
        if let Some(vm) = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(owner, _)| *owner == thread)
            .map(|(_, vm)| Arc::clone(vm))
        {
            return Some(vm);
        }

        let vm = Arc::new(Mutex::new(WorkerVm::acquire()?));
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((thread, Arc::clone(&vm)));
        Some(vm)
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
    owner_ctx: super::Ctx,
    work_ctx_ref: LuaRef,
}

/// Process-wide table of in-flight work payloads shared between the owning loop thread
/// and the libuv worker thread pool, keyed by `uv_work_t` address.
static LIVE_WORK_PAYLOADS: OnceLock<Mutex<BTreeMap<usize, Arc<Mutex<WorkPayload>>>>> =
    OnceLock::new();

fn live_work_payloads() -> &'static Mutex<BTreeMap<usize, Arc<Mutex<WorkPayload>>>> {
    LIVE_WORK_PAYLOADS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

thread_local! {
    /// Owns the libuv `Request` storage for each in-flight `uv_queue_work` on its owning loop thread.
    static LIVE_WORK_REQS: RefCell<BTreeMap<usize, Request>> = const { RefCell::new(BTreeMap::new()) };
}

/// Dump the Lua function at `index` into bytecode bytes.
pub(super) fn dump_lua_function(s: LuvStack, index: i32) -> Vec<u8> {
    if s.is_string(index) {
        return s.bytes_at(index).to_vec();
    }
    if s.type_at(index) < 0 && s.get_top() + 1 == index {
        s.push_nil(); // luv names a missing function nil
    }
    s.check_type(index, 6);
    s.inner()
        .dump_function(index)
        .unwrap_or_else(|()| s.raise_error("Error: unable to dump given function"))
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
    let code = dump_lua_function(s, 1);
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

extern "C-unwind" fn work_call(lua: LuaStack) -> i32 {
    let s = LuvStack::from_lua(lua);
    let req_addr = s.inner().to_userdata(1).addr();
    let Some(entry) = live_work_payloads()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&req_addr)
        .cloned()
    else {
        return 0;
    };
    let (code, args) = {
        let mut payload = entry.lock().unwrap_or_else(PoisonError::into_inner);
        (
            Arc::clone(&payload.code),
            core::mem::take(&mut payload.args),
        )
    };
    s.set_top(0);

    s.push_bytes(&code);
    s.raw_get(REGISTRY);
    if s.type_at(-1) != FUNCTION {
        s.pop(1);
        if s.inner().load_buffer(&code, c"=pool") != 0 {
            let message = String::from_utf8_lossy(s.bytes_at(-1));
            eprintln!("Uncaught Error in work callback: {message}");
            s.inner().rethrow_error();
        }
        s.push_bytes(&code);
        s.push_value(-2);
        s.raw_set(REGISTRY);
    }

    let (nargs, cloned) = push_args(s, &args);
    let completed = super::with_ctx(s, |ctx| ctx.thread_pcall)
        .is_some_and(|pcall| pcall(lua, nargs, -1, NO_EXIT) >= 0);
    let captured = completed.then(|| capture_args(s, 1, s.get_top(), false));
    clear_pushed_userdata(s, &cloned);
    drop(cloned);
    match captured {
        Some(Ok(values)) => {
            entry.lock().unwrap_or_else(PoisonError::into_inner).rets = values.args;
        }
        Some(Err((kind, position))) => raise_arg_error(s, kind, position),
        None => {}
    }
    0
}

extern "C-unwind" fn work_worker_cb(req: Req<'_>) {
    let Some(entry) = live_work_payloads()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&req.as_ptr().addr())
        .cloned()
    else {
        return;
    };
    let pool = Arc::clone(&entry.lock().unwrap_or_else(PoisonError::into_inner).pool);
    if let Some(vm_lock) = pool.vm() {
        let vm = vm_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let lua = vm.stack();
        let ctx = context(LuvStack::from_lua(lua));
        struct UnbindCtx(super::Ctx);
        impl Drop for UnbindCtx {
            fn drop(&mut self) {
                super::forget_ctx(self.0);
            }
        }
        let _unbind = UnbindCtx(ctx);
        if let Some(pcall) = ctx.get().thread_cpcall {
            pcall(lua, work_call, req.as_ptr(), NO_EXIT);
        }
    }
}

extern "C-unwind" fn after_work_cb(done: Done<'_>, _status: i32) {
    let addr = done.address();
    let _ = LIVE_WORK_REQS.try_with(|reqs| {
        if let Ok(mut reqs) = reqs.try_borrow_mut()
            && let Some(req) = reqs.remove(&addr)
        {
            req.finish(&done);
        }
    });
    let Some(entry) = live_work_payloads()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&addr)
    else {
        return;
    };
    let (owner_ctx, after_cb, rets, arg_refs, work_ctx_ref) = {
        let mut payload = entry.lock().unwrap_or_else(PoisonError::into_inner);
        (
            payload.owner_ctx,
            payload.after_cb,
            core::mem::take(&mut payload.rets),
            core::mem::take(&mut payload.arg_refs),
            payload.work_ctx_ref,
        )
    };
    let ctx = owner_ctx.get();
    let s = ctx.state;
    if after_cb != NOREF {
        s.raw_geti(REGISTRY, after_cb);
        let (nrets, cloned) = push_args(s, &rets);
        ctx.call_event(nrets);
        clear_pushed_userdata(s, &cloned);
    }
    release_parent_refs(s, &arg_refs);
    if work_ctx_ref != NOREF {
        s.inner().unref_registry(REGISTRY, work_ctx_ref);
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
    let captured = match capture_args(s, 2, top, true) {
        Ok(values) => values,
        Err((kind, position)) => raise_arg_error(s, kind, position),
    };
    let Some(pool) = pool_for(s) else {
        release_parent_refs(s, &captured.parent_refs);
        return s.push_error(-libc::EINVAL);
    };
    let ctx = context(s);
    let loop_ = ctx.get().open_loop(s);
    s.push_value(1);
    let work_ctx_ref = s.ref_registry();

    let request = Request::new(ReqKind::Work);
    let req_addr = request.native().as_ptr().addr();
    live_work_payloads()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(
            req_addr,
            Arc::new(Mutex::new(WorkPayload {
                pool,
                code,
                after_cb,
                args: captured.args,
                arg_refs: captured.parent_refs,
                rets: Vec::new(),
                owner_ctx: ctx,
                work_ctx_ref,
            })),
        );

    let ret = request.submit(|r| uv::uv_queue_work(loop_, r, work_worker_cb, after_work_cb));
    if ret < 0 {
        if let Some(entry) = live_work_payloads()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&req_addr)
        {
            let payload = entry.lock().unwrap_or_else(PoisonError::into_inner);
            release_parent_refs(s, &payload.arg_refs);
            if payload.work_ctx_ref != NOREF {
                s.inner().unref_registry(REGISTRY, payload.work_ctx_ref);
            }
        }
        return s.push_error(ret);
    }
    let _ = LIVE_WORK_REQS.try_with(|reqs| {
        if let Ok(mut reqs) = reqs.try_borrow_mut() {
            reqs.insert(req_addr, request);
        }
    });
    s.push_bool(true);
    1
}
