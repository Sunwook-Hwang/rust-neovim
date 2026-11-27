//! Steel bindings for `vim.uv` threads, threadpool work, async handles,
//! semaphores, and thread resource usage:
//! - Async: `uv-new-async`, `uv-async-send`, `uv-async-close`, `uv-async-is-closing`
//! - Work / threadpool: `uv-new-work`, `uv-queue-work` (alias `uv-work-queue`)
//! - Threads: `uv-new-thread`, `uv-thread-self`, `uv-thread-equal`,
//!   `uv-thread-join`, `uv-thread-detach`, `uv-thread-getpriority`,
//!   `uv-thread-setpriority`, `uv-thread-getaffinity`, `uv-thread-setaffinity`,
//!   `uv-thread-getcpu`, `uv-thread-getname`, `uv-thread-setname`
//! - Semaphores: `uv-new-sem`, `uv-sem-post`, `uv-sem-wait`, `uv-sem-trywait`
//! - Thread rusage: `uv-getrusage-thread`

use core::ffi::{CStr, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use ::steel::{
    SteelVal,
    gc::Gc,
    rvals::{Custom, CustomType, FromSteelVal, IntoSteelVal, SteelHashMap, SteelVector},
    steel_vm::builtin::{Arity, BuiltInModule},
    steel_vm::engine::Engine,
};

use crate::ffi::{libc_ext, libuv};
use crate::runtime_rs::uv::{
    backend::libuv::handles::with_loop,
    error::{UvError, UvResult},
    native::thread as native_thread,
    work,
};

use super::{
    Result, RootedCallback, absent, bind, bytes, error_text, field, filesystem_path, integer,
    invalid, lua_bytes, luv_result, path, record, string, uv,
};

pub(super) const UV_ASYNC_HANDLE_KIND: i32 = 1;

// ---------------------------------------------------------------------------
// Send-safe values exchanged with OS threads, threadpool workers, and async handles
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum ThreadVal {
    Void,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    Bytes(Vec<u8>),
    Array(Vec<ThreadVal>),
    Dict(Vec<(String, ThreadVal)>),
    Sem(Arc<SemInner>),
    Async(Arc<AsyncInner>),
}

fn steel_to_thread_val(value: &SteelVal) -> Result<ThreadVal> {
    if let Ok(sem) = SemHandle::from_steelval(value) {
        return Ok(ThreadVal::Sem(sem.0));
    }
    if let Ok(async_h) = AsyncHandle::from_steelval(value) {
        return Ok(ThreadVal::Async(async_h.0));
    }
    match value {
        SteelVal::Void => Ok(ThreadVal::Void),
        SteelVal::BoolV(b) => Ok(ThreadVal::Bool(*b)),
        SteelVal::IntV(n) => Ok(ThreadVal::Int(*n as i64)),
        SteelVal::NumV(f) => Ok(ThreadVal::Float(*f)),
        SteelVal::StringV(s) | SteelVal::SymbolV(s) => Ok(ThreadVal::String(s.as_str().to_owned())),
        SteelVal::ByteVector(_) => Ok(ThreadVal::Bytes(bytes(value)?)),
        SteelVal::VectorV(items) => Ok(ThreadVal::Array(
            items
                .iter()
                .map(steel_to_thread_val)
                .collect::<Result<Vec<_>>>()?,
        )),
        SteelVal::MutableVector(items) => Ok(ThreadVal::Array(items.borrow(|items| {
            items
                .iter()
                .map(steel_to_thread_val)
                .collect::<Result<Vec<_>>>()
        })?)),
        SteelVal::ListV(items) => Ok(ThreadVal::Array(
            items
                .iter()
                .map(steel_to_thread_val)
                .collect::<Result<Vec<_>>>()?,
        )),
        SteelVal::HashMapV(map) => {
            let mut pairs = Vec::with_capacity(map.len());
            for (k, v) in map.iter() {
                let key = match k {
                    SteelVal::StringV(s) | SteelVal::SymbolV(s) => s.as_str().to_owned(),
                    SteelVal::IntV(i) => i.to_string(),
                    _ => {
                        return Err(invalid(
                            "thread dict keys must be strings, symbols, or ints",
                        ));
                    }
                };
                pairs.push((key, steel_to_thread_val(v)?));
            }
            Ok(ThreadVal::Dict(pairs))
        }
        _ => Err(invalid(
            "unsupported Steel value for cross-thread UV transfer",
        )),
    }
}

fn thread_val_to_steel(value: ThreadVal) -> Result<SteelVal> {
    Ok(match value {
        ThreadVal::Void => SteelVal::Void,
        ThreadVal::Bool(b) => SteelVal::BoolV(b),
        ThreadVal::Int(n) => n.into_steelval()?,
        ThreadVal::Float(f) => SteelVal::NumV(f),
        ThreadVal::String(s) => s.into(),
        ThreadVal::Bytes(b) => lua_bytes(b),
        ThreadVal::Array(items) => {
            let vals = items
                .into_iter()
                .map(thread_val_to_steel)
                .collect::<Result<Vec<_>>>()?;
            SteelVal::VectorV(SteelVector::from_iter(vals))
        }
        ThreadVal::Dict(pairs) => {
            let mut map = ::steel::HashMap::new();
            for (k, v) in pairs {
                map.insert(k.into(), thread_val_to_steel(v)?);
            }
            SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
        }
        ThreadVal::Sem(inner) => SemHandle(inner).into_steelval()?,
        ThreadVal::Async(inner) => AsyncHandle(inner).into_steelval()?,
    })
}

fn eval_in_worker_engine(
    code: &str,
    args: Vec<ThreadVal>,
) -> std::result::Result<ThreadVal, String> {
    let mut engine = Engine::new_base();
    engine.register_module(build_worker_uv_module());
    let steel_args = args
        .into_iter()
        .map(thread_val_to_steel)
        .collect::<Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    engine.register_value(
        "rvim/thread-args",
        SteelVal::ListV(steel_args.iter().cloned().collect()),
    );
    let mut results = engine
        .compile_and_run_raw_program(code.to_owned())
        .map_err(|e| e.to_string())?;
    let last = results.pop().unwrap_or(SteelVal::Void);
    let final_val = if last.is_function() {
        engine
            .call_function_with_args(last, steel_args)
            .map_err(|e| e.to_string())?
    } else {
        last
    };
    steel_to_thread_val(&final_val).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Semaphores (`uv_sem_t`)
// ---------------------------------------------------------------------------

#[repr(C, align(8))]
struct SemStorage([u8; 64]);

struct SemInner {
    storage: *mut SemStorage,
}

// SAFETY: `uv_sem_t` is designed for concurrent cross-thread post/wait/trywait.
// `Arc<SemInner>` destroys the semaphore only when the final reference drops.
unsafe impl Send for SemInner {}
// SAFETY: `uv_sem_post` / `uv_sem_wait` / `uv_sem_trywait` are thread-safe OS primitives.
unsafe impl Sync for SemInner {}

impl Drop for SemInner {
    fn drop(&mut self) {
        if !self.storage.is_null() {
            // SAFETY: `storage` was initialized by `uv_sem_init` and is uniquely owned on final drop.
            unsafe {
                native_thread::uv_sem_destroy(self.storage.cast());
                drop(Box::from_raw(self.storage));
            }
            self.storage = ptr::null_mut();
        }
    }
}

#[derive(Clone)]
struct SemHandle(Arc<SemInner>);

impl Custom for SemHandle {
    fn equality_hint(&self, other: &dyn CustomType) -> bool {
        other
            .as_any_ref()
            .downcast_ref::<Self>()
            .is_some_and(|other| Arc::ptr_eq(&self.0, &other.0))
    }
}

fn sem_new(val: u32) -> UvResult<SemHandle> {
    let storage = Box::into_raw(Box::new(SemStorage([0u8; 64])));
    // SAFETY: `storage` is 8-byte aligned and 64 bytes, large enough for `uv_sem_t`.
    let rc = unsafe { native_thread::uv_sem_init(storage.cast(), val) };
    if rc < 0 {
        // SAFETY: `uv_sem_init` failed, so reclaim the allocation without calling `uv_sem_destroy`.
        unsafe { drop(Box::from_raw(storage)) };
        return Err(UvError(rc));
    }
    Ok(SemHandle(Arc::new(SemInner { storage })))
}

fn sem_post_impl(sem: &SemHandle) {
    // SAFETY: `sem.0.storage` stays live while `Arc<SemInner>` is held.
    unsafe { native_thread::uv_sem_post(sem.0.storage.cast()) };
}

fn sem_wait_impl(sem: &SemHandle) {
    // SAFETY: `sem.0.storage` stays live while `Arc<SemInner>` is held.
    unsafe { native_thread::uv_sem_wait(sem.0.storage.cast()) };
}

fn sem_trywait_impl(sem: &SemHandle) -> bool {
    // SAFETY: `sem.0.storage` stays live while `Arc<SemInner>` is held.
    unsafe { native_thread::uv_sem_trywait(sem.0.storage.cast()) == 0 }
}

// ---------------------------------------------------------------------------
// Async handle (`uv_async_t`)
// ---------------------------------------------------------------------------

struct AsyncInner {
    raw: AtomicPtr<c_void>,
    closed: AtomicBool,
    payload: Mutex<Vec<ThreadVal>>,
    walk: Mutex<Option<super::WalkToken>>,
}

// SAFETY: `uv_async_send` is explicitly thread-safe in libuv; `payload` is Mutex-guarded;
// `raw` is only closed and freed on the main loop thread.
unsafe impl Send for AsyncInner {}
// SAFETY: Shared access only touches `AtomicBool`, `AtomicPtr`, `Mutex`, and `uv_async_send`.
unsafe impl Sync for AsyncInner {}

struct AsyncBox {
    inner: Arc<AsyncInner>,
    callback: RootedCallback,
}

unsafe extern "C" fn steel_async_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_async_t` running on the main loop thread,
    // whose data pointer is a live `Box<AsyncBox>` until `steel_async_close_cb`.
    unsafe {
        let data = libuv::uv_handle_get_data(raw).cast::<AsyncBox>();
        if data.is_null() {
            return;
        }
        let boxed = &*data;
        let args = core::mem::take(
            &mut *boxed
                .inner
                .payload
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let steel_args = args
            .into_iter()
            .filter_map(|v| thread_val_to_steel(v).ok())
            .collect::<Vec<_>>();
        boxed.callback.fast(&steel_args);
    }
}

unsafe extern "C" fn steel_async_close_cb(raw: *mut c_void) {
    // SAFETY: `raw` was allocated with `libc_ext::malloc` and `data` was allocated
    // with `Box::into_raw(Box::new(AsyncBox { .. }))` in `async_new`. Runs once on main loop.
    unsafe {
        let data = libuv::uv_handle_get_data(raw).cast::<AsyncBox>();
        libuv::uv_handle_set_data(raw, ptr::null_mut());
        if !data.is_null() {
            let boxed = Box::from_raw(data);
            boxed.inner.raw.store(ptr::null_mut(), Ordering::Release);
            drop(boxed);
        }
        libc_ext::free(raw);
    }
}

#[derive(Clone)]
struct AsyncHandle(Arc<AsyncInner>);

impl Custom for AsyncHandle {
    fn equality_hint(&self, other: &dyn CustomType) -> bool {
        other
            .as_any_ref()
            .downcast_ref::<Self>()
            .is_some_and(|other| Arc::ptr_eq(&self.0, &other.0))
    }
}

fn async_new(callback: RootedCallback) -> UvResult<AsyncHandle> {
    with_loop(|loop_| {
        // SAFETY: `uv_handle_size(UV_ASYNC)` returns the byte size of `uv_async_t`.
        let size = unsafe { libuv::uv_handle_size(UV_ASYNC_HANDLE_KIND) };
        // SAFETY: `malloc` returns an aligned allocation for `uv_async_t` or null.
        let raw = unsafe { libc_ext::malloc(size) };
        if raw.is_null() {
            return Err(UvError(-12)); // UV_ENOMEM
        }
        // SAFETY: `loop_` is live and `raw` has size `uv_handle_size(UV_ASYNC)`.
        let rc = unsafe { libuv::uv_async_init(loop_, raw, steel_async_cb) };
        if rc < 0 {
            // SAFETY: `uv_async_init` failed, so `raw` is not registered with the loop.
            unsafe { libc_ext::free(raw) };
            return Err(UvError(rc));
        }
        let inner = Arc::new(AsyncInner {
            raw: AtomicPtr::new(raw),
            closed: AtomicBool::new(false),
            payload: Mutex::new(Vec::new()),
            walk: Mutex::new(Some(super::register_walk_handle("async"))),
        });
        let boxed = Box::into_raw(Box::new(AsyncBox {
            inner: Arc::clone(&inner),
            callback,
        }));
        // SAFETY: `raw` is an initialized `uv_async_t`; `boxed` stays live until `steel_async_close_cb`.
        unsafe { libuv::uv_handle_set_data(raw, boxed.cast()) };
        Ok(AsyncHandle(inner))
    })
}

fn async_send_impl(handle: &AsyncHandle, args: Vec<ThreadVal>) -> UvResult<()> {
    if handle.0.closed.load(Ordering::Acquire) {
        return Err(UvError(-22)); // UV_EINVAL
    }
    let raw = handle.0.raw.load(Ordering::Acquire);
    if raw.is_null() {
        return Err(UvError(-22));
    }
    *handle
        .0
        .payload
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = args;
    // SAFETY: `raw` is a live, non-closing `uv_async_t` and `uv_async_send` is thread-safe.
    let rc = unsafe { libuv::uv_async_send(raw) };
    if rc < 0 { Err(UvError(rc)) } else { Ok(()) }
}

fn async_close_impl(handle: &AsyncHandle) {
    if handle.0.closed.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = handle
        .0
        .walk
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    let raw = handle.0.raw.load(Ordering::Acquire);
    if raw.is_null() {
        return;
    }
    // SAFETY: Runs on the main loop thread; `raw` is a live `uv_async_t`.
    unsafe {
        if libuv::uv_is_closing(raw) == 0 {
            libuv::uv_close(raw, Some(steel_async_close_cb));
        }
    }
}

fn async_is_closing_impl(handle: &AsyncHandle) -> bool {
    if handle.0.closed.load(Ordering::Acquire) {
        return true;
    }
    let raw = handle.0.raw.load(Ordering::Acquire);
    if raw.is_null() {
        return true;
    }
    // SAFETY: `raw` is a live `uv_async_t`.
    unsafe { libuv::uv_is_closing(raw) != 0 }
}

// ---------------------------------------------------------------------------
// OS Threads (`uv_thread_t`)
// ---------------------------------------------------------------------------

#[repr(C)]
struct ThreadOptions {
    flags: u32,
    stack_size: usize,
}

struct ThreadStart {
    code: String,
    args: Vec<ThreadVal>,
}

#[derive(Clone)]
struct ThreadHandle(Arc<Mutex<usize>>);

impl ThreadHandle {
    fn tid(&self) -> usize {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Custom for ThreadHandle {
    fn equality_hint(&self, other: &dyn CustomType) -> bool {
        other.as_any_ref().downcast_ref::<Self>().is_some_and(|o| {
            let a = self.tid();
            let b = o.tid();
            // SAFETY: `uv_thread_equal` reads two `uv_thread_t` values by pointer.
            unsafe { native_thread::uv_thread_equal(&raw const a, &raw const b) != 0 }
        })
    }
}

unsafe extern "C" fn run_steel_thread(start: *mut c_void) {
    // SAFETY: `uv_thread_create_ex` transferred ownership of `Box<ThreadStart>` to this thread.
    let start = unsafe { Box::from_raw(start.cast::<ThreadStart>()) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = eval_in_worker_engine(&start.code, start.args);
    }));
}

fn rusage_to_steel(r: &UvRusage) -> Result<SteelVal> {
    record([
        (
            "utime",
            record([
                ("sec", r.ru_utime.tv_sec.into_steelval()?),
                ("usec", r.ru_utime.tv_usec.into_steelval()?),
            ])?,
        ),
        (
            "stime",
            record([
                ("sec", r.ru_stime.tv_sec.into_steelval()?),
                ("usec", r.ru_stime.tv_usec.into_steelval()?),
            ])?,
        ),
        ("maxrss", (r.ru_maxrss as i64).into_steelval()?),
        ("ixrss", (r.ru_ixrss as i64).into_steelval()?),
        ("idrss", (r.ru_idrss as i64).into_steelval()?),
        ("isrss", (r.ru_isrss as i64).into_steelval()?),
        ("minflt", (r.ru_minflt as i64).into_steelval()?),
        ("majflt", (r.ru_majflt as i64).into_steelval()?),
        ("nswap", (r.ru_nswap as i64).into_steelval()?),
        ("inblock", (r.ru_inblock as i64).into_steelval()?),
        ("oublock", (r.ru_oublock as i64).into_steelval()?),
        ("msgsnd", (r.ru_msgsnd as i64).into_steelval()?),
        ("msgrcv", (r.ru_msgrcv as i64).into_steelval()?),
        ("nsignals", (r.ru_nsignals as i64).into_steelval()?),
        ("nvcsw", (r.ru_nvcsw as i64).into_steelval()?),
        ("nivcsw", (r.ru_nivcsw as i64).into_steelval()?),
    ])
}

#[repr(C)]
struct UvTimeval {
    tv_sec: i64,
    tv_usec: i64,
}

#[repr(C)]
struct UvRusage {
    ru_utime: UvTimeval,
    ru_stime: UvTimeval,
    ru_maxrss: u64,
    ru_ixrss: u64,
    ru_idrss: u64,
    ru_isrss: u64,
    ru_minflt: u64,
    ru_majflt: u64,
    ru_nswap: u64,
    ru_inblock: u64,
    ru_oublock: u64,
    ru_msgsnd: u64,
    ru_msgrcv: u64,
    ru_nsignals: u64,
    ru_nvcsw: u64,
    ru_nivcsw: u64,
}

fn getrusage_thread_impl() -> UvResult<UvRusage> {
    let mut rusage = MaybeUninit::<UvRusage>::zeroed();
    // SAFETY: `UvRusage` matches libuv's `uv_rusage_t` ABI.
    let rc = unsafe { libuv::uv_getrusage_thread(rusage.as_mut_ptr().cast()) };
    if rc < 0 {
        return Err(UvError(rc));
    }
    // SAFETY: `uv_getrusage_thread` initialized all fields on success.
    Ok(unsafe { rusage.assume_init() })
}

// ---------------------------------------------------------------------------
// Threadpool Work (`uv-new-work`, `uv-queue-work`, `uv-work-queue`)
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum WorkOp {
    Tags,
    GitMarks,
    Scheme(Arc<String>),
}

#[derive(Clone)]
struct Work {
    operation: WorkOp,
    after: Rc<RootedCallback>,
}

impl Custom for Work {}

fn git_marks(value: work::flash::GitMarks) -> Result<SteelVal> {
    let marks = value
        .marks
        .into_iter()
        .map(|(row, text, kind)| {
            vec![
                row.into_steelval()?,
                text.to_owned().into(),
                kind.to_owned().into(),
            ]
            .into_steelval()
        })
        .collect::<Result<Vec<_>>>()?;
    let hunks = value
        .hunks
        .into_iter()
        .map(|hunk| hunk.to_vec())
        .collect::<Vec<_>>();
    record([
        ("marks", marks.into_steelval()?),
        ("hunks", hunks.into_steelval()?),
    ])
}

fn queue_work_impl(args: &[SteelVal]) -> Result<SteelVal> {
    let worker = Work::from_steelval(&args[0])?;
    let after = worker.after;
    match worker.operation {
        WorkOp::Tags => {
            if args.len() != 6 {
                return Err(invalid("merge-tags work expects 5 arguments"));
            }
            let content = bytes(&args[1])?;
            let path_val = filesystem_path(&args[2])?;
            let target = filesystem_path(&args[3])?;
            let replaced = bytes(&args[4])?;
            let replace_all = bool::from_steelval(&args[5])?;
            uv(work::queue_work(
                move || {
                    work::flash::merge_tags(&content, &path_val, &target, &replaced, replace_all)
                },
                move |result| match result {
                    Ok(Ok(())) => after.fast(&[SteelVal::BoolV(true), String::new().into()]),
                    Ok(Err(error)) => {
                        after.fast(&[SteelVal::BoolV(false), error.to_string().into()])
                    }
                    Err(error) => after.fast(&[SteelVal::BoolV(false), error_text(error).into()]),
                },
            ))?;
        }
        WorkOp::GitMarks => {
            if args.len() != 6 {
                return Err(invalid("git-marks work expects 5 arguments"));
            }
            let base = bytes(&args[1])?;
            let current = bytes(&args[2])?;
            let line_count = integer(&args[3])?;
            let dos = bool::from_steelval(&args[4])?;
            let bom = bool::from_steelval(&args[5])?;
            uv(work::queue_work(
                move || work::flash::compute_git_marks(&base, &current, line_count, dos, bom),
                move |result| {
                    let converted = uv(result).and_then(|result| {
                        result
                            .map_err(|error| invalid(format!("{error:?}")))
                            .and_then(git_marks)
                    });
                    match converted {
                        Ok(value) => after.fast(&[SteelVal::BoolV(true), value]),
                        Err(error) => {
                            after.fast(&[SteelVal::BoolV(false), error.to_string().into()])
                        }
                    }
                },
            ))?;
        }
        WorkOp::Scheme(code) => {
            let thread_args = args[1..]
                .iter()
                .map(steel_to_thread_val)
                .collect::<Result<Vec<_>>>()?;
            uv(work::queue_work(
                move || eval_in_worker_engine(&code, thread_args),
                move |result| match result {
                    Ok(Ok(val)) => {
                        if let Ok(steel_val) = thread_val_to_steel(val) {
                            after.fast(&[steel_val]);
                        }
                    }
                    Ok(Err(err)) => {
                        after.fast(&[SteelVal::Void, err.into()]);
                    }
                    Err(err) => {
                        after.fast(&[SteelVal::Void, error_text(err).into()]);
                    }
                },
            ))?;
        }
    }
    Ok(SteelVal::BoolV(true))
}

// ---------------------------------------------------------------------------
// Thread-safe worker-engine subset of `rvim/uv`
// ---------------------------------------------------------------------------

fn build_worker_uv_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/uv");
    bind!(module, "uv-sem-post", 1, 1, |args| {
        sem_post_impl(&SemHandle::from_steelval(&args[0])?);
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-sem-wait", 1, 1, |args| {
        sem_wait_impl(&SemHandle::from_steelval(&args[0])?);
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-sem-trywait", 1, 1, |args| {
        Ok(SteelVal::BoolV(sem_trywait_impl(
            &SemHandle::from_steelval(&args[0])?,
        )))
    });
    bind!(module, "uv-async-send", 1, 16, |args| {
        let handle = AsyncHandle::from_steelval(&args[0])?;
        let payload = args[1..]
            .iter()
            .map(steel_to_thread_val)
            .collect::<Result<Vec<_>>>()?;
        luv_result(async_send_impl(&handle, payload), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    bind!(module, "uv-thread-self", 0, 0, |_args| {
        let tid = native_thread::uv_thread_self();
        ThreadHandle(Arc::new(Mutex::new(tid))).into_steelval()
    });
    bind!(module, "uv-thread-setname", 1, 1, |args| {
        let name = path(&args[0])?;
        // SAFETY: `name` is a live NUL-terminated C string.
        let rc = unsafe { native_thread::uv_thread_setname(name.as_ptr().cast()) };
        luv_result(if rc < 0 { Err(UvError(rc)) } else { Ok(()) }, &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    bind!(module, "uv-getrusage-thread", 0, 0, |_args| {
        luv_result(getrusage_thread_impl(), &[], |r| rusage_to_steel(&r))
    });
    module
}

// ---------------------------------------------------------------------------
// Main-thread `rvim/uv` registration
// ---------------------------------------------------------------------------

pub(super) fn register(module: &mut BuiltInModule) {
    // --- Async handles ---
    bind!(module, "uv-new-async", 1, 1, |args| {
        let cb = RootedCallback::new(&args[0])?;
        luv_result(async_new(cb), &[], IntoSteelVal::into_steelval)
    });
    bind!(module, "uv-async-send", 1, 16, |args| {
        let handle = AsyncHandle::from_steelval(&args[0])?;
        let payload = args[1..]
            .iter()
            .map(steel_to_thread_val)
            .collect::<Result<Vec<_>>>()?;
        luv_result(async_send_impl(&handle, payload), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    bind!(module, "uv-async-close", 1, 1, |args| {
        async_close_impl(&AsyncHandle::from_steelval(&args[0])?);
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-async-is-closing", 1, 1, |args| {
        Ok(SteelVal::BoolV(async_is_closing_impl(
            &AsyncHandle::from_steelval(&args[0])?,
        )))
    });

    // --- Threadpool Work ---
    bind!(module, "uv-new-work", 2, 2, |args| {
        let spec = String::from_steelval(&args[0])?;
        let operation = match spec.as_str() {
            "merge-tags" => WorkOp::Tags,
            "git-marks" => WorkOp::GitMarks,
            _ => WorkOp::Scheme(Arc::new(spec)),
        };
        Work {
            operation,
            after: Rc::new(RootedCallback::new(&args[1])?),
        }
        .into_steelval()
    });
    bind!(module, "uv-queue-work", 1, 16, |args| {
        queue_work_impl(args)
    });
    bind!(module, "uv-work-queue", 1, 16, |args| {
        queue_work_impl(args)
    });

    // --- OS Threads ---
    bind!(module, "uv-new-thread", 1, 16, |args| {
        let mut cbidx = 0usize;
        let mut options = ThreadOptions {
            flags: 0,
            stack_size: 0,
        };
        if matches!(args[0], SteelVal::HashMapV(_)) {
            if args.len() < 2 {
                return Err(invalid("uv-new-thread: expected worker code string"));
            }
            if let Some(sz) = field(&args[0], "stack_size")?
                && !absent(sz)
            {
                options.flags = 1;
                options.stack_size = integer::<usize>(sz)?;
            }
            cbidx = 1;
        }
        // Ensure at least a 4 MiB stack for worker Steel VM execution (macOS default
        // pthread stack is 512 KiB, which can overflow during Scheme compilation).
        const MIN_STEEL_THREAD_STACK: usize = 4 * 1024 * 1024;
        options.flags = 1;
        options.stack_size = options.stack_size.max(MIN_STEEL_THREAD_STACK);
        let code = String::from_steelval(&args[cbidx])?;
        let thread_args = args[cbidx + 1..]
            .iter()
            .map(steel_to_thread_val)
            .collect::<Result<Vec<_>>>()?;
        let start = Box::into_raw(Box::new(ThreadStart {
            code,
            args: thread_args,
        }));
        let mut tid = 0usize;
        // SAFETY: `options` and `tid` are stack-owned; `start` transfers to `run_steel_thread` on success.
        let rc = unsafe {
            native_thread::uv_thread_create_ex(
                &raw mut tid,
                (&raw const options).cast(),
                run_steel_thread,
                start.cast(),
            )
        };
        if rc < 0 {
            // SAFETY: Thread creation failed, so reclaim `start` here.
            unsafe { drop(Box::from_raw(start)) };
            return luv_result::<SteelVal>(Err(UvError(rc)), &[], Ok);
        }
        ThreadHandle(Arc::new(Mutex::new(tid))).into_steelval()
    });
    bind!(module, "uv-thread-self", 0, 0, |_args| {
        let tid = native_thread::uv_thread_self();
        ThreadHandle(Arc::new(Mutex::new(tid))).into_steelval()
    });
    bind!(module, "uv-thread-equal", 2, 2, |args| {
        let left = ThreadHandle::from_steelval(&args[0])?.tid();
        let right = ThreadHandle::from_steelval(&args[1])?.tid();
        // SAFETY: `uv_thread_equal` reads both thread IDs by pointer.
        let eq = unsafe { native_thread::uv_thread_equal(&raw const left, &raw const right) != 0 };
        Ok(SteelVal::BoolV(eq))
    });
    bind!(module, "uv-thread-join", 1, 1, |args| {
        let handle = ThreadHandle::from_steelval(&args[0])?;
        let mut tid = handle.tid();
        // SAFETY: Forwards join to libuv; zeroes stored tid on success.
        let rc = unsafe { native_thread::uv_thread_join(&raw mut tid) };
        if rc < 0 {
            return luv_result::<SteelVal>(Err(UvError(rc)), &[], Ok);
        }
        *handle
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = 0;
        Ok(SteelVal::BoolV(true))
    });
    bind!(module, "uv-thread-detach", 1, 1, |args| {
        let handle = ThreadHandle::from_steelval(&args[0])?;
        let mut tid = handle.tid();
        // SAFETY: Forwards detach to libuv; zeroes stored tid on success.
        let rc = unsafe { native_thread::uv_thread_detach(&raw mut tid) };
        if rc < 0 {
            return luv_result::<SteelVal>(Err(UvError(rc)), &[], Ok);
        }
        *handle
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = 0;
        Ok(SteelVal::BoolV(true))
    });
    bind!(module, "uv-thread-getpriority", 1, 1, |args| {
        let tid = ThreadHandle::from_steelval(&args[0])?.tid();
        let mut prio = 0i32;
        // SAFETY: `prio` is a live out-pointer.
        let rc = unsafe { native_thread::uv_thread_getpriority(tid, &raw mut prio) };
        luv_result(if rc < 0 { Err(UvError(rc)) } else { Ok(prio) }, &[], |p| {
            Ok(SteelVal::IntV(p as isize))
        })
    });
    bind!(module, "uv-thread-setpriority", 2, 2, |args| {
        let tid = ThreadHandle::from_steelval(&args[0])?.tid();
        let prio: i32 = integer(&args[1])?;
        // SAFETY: Forwards priority update to libuv.
        let rc = unsafe { native_thread::uv_thread_setpriority(tid, prio) };
        luv_result(if rc < 0 { Err(UvError(rc)) } else { Ok(()) }, &[], |()| {
            Ok(SteelVal::BoolV(true))
        })
    });
    bind!(module, "uv-thread-getaffinity", 1, 2, |args| {
        let mut tid = ThreadHandle::from_steelval(&args[0])?.tid();
        let default_size = native_thread::uv_cpumask_size();
        if default_size < 0 {
            return luv_result::<SteelVal>(Err(UvError(default_size)), &[], Ok);
        }
        let mask_size = match args.get(1) {
            Some(v) if !absent(v) => integer::<i32>(v)?,
            _ => default_size,
        };
        if mask_size < default_size {
            return Err(invalid("cpumask size too small"));
        }
        let mut mask = vec![0u8; mask_size as usize];
        // SAFETY: `mask` has length `mask_size >= default_size`.
        let rc = unsafe {
            native_thread::uv_thread_getaffinity(&raw mut tid, mask.as_mut_ptr(), mask.len())
        };
        luv_result(if rc < 0 { Err(UvError(rc)) } else { Ok(mask) }, &[], |m| {
            Ok(SteelVal::VectorV(SteelVector::from_iter(
                m.into_iter().map(|b| SteelVal::BoolV(b != 0)),
            )))
        })
    });
    bind!(module, "uv-thread-setaffinity", 2, 3, |args| {
        let mut tid = ThreadHandle::from_steelval(&args[0])?.tid();
        let input: Vec<SteelVal> = match &args[1] {
            SteelVal::VectorV(v) => v.iter().cloned().collect(),
            SteelVal::MutableVector(v) => v.borrow(|items| items.to_vec()),
            SteelVal::ListV(l) => l.iter().cloned().collect(),
            _ => return Err(invalid("expected a vector or list for cpumask")),
        };
        let get_old = args.get(2).is_some_and(|v| !absent(v));
        let min_size = native_thread::uv_cpumask_size();
        if min_size < 0 {
            return luv_result::<SteelVal>(Err(UvError(min_size)), &[], Ok);
        }
        let mask_size = input.len().max(min_size as usize);
        let mut mask = vec![0u8; mask_size];
        for (slot, val) in mask.iter_mut().zip(input.iter()) {
            *slot = u8::from(!absent(val));
        }
        let mut old_mask = if get_old {
            vec![0u8; mask_size]
        } else {
            Vec::new()
        };
        let old_ptr = if get_old {
            old_mask.as_mut_ptr()
        } else {
            ptr::null_mut()
        };
        // SAFETY: `mask` (and `old_mask` when non-null) have length `mask_size >= min_size`.
        let rc = unsafe {
            native_thread::uv_thread_setaffinity(
                &raw mut tid,
                mask.as_mut_ptr(),
                old_ptr,
                mask_size,
            )
        };
        luv_result(if rc < 0 { Err(UvError(rc)) } else { Ok(()) }, &[], |()| {
            if get_old {
                Ok(SteelVal::VectorV(SteelVector::from_iter(
                    old_mask.into_iter().map(|b| SteelVal::BoolV(b != 0)),
                )))
            } else {
                Ok(SteelVal::BoolV(true))
            }
        })
    });
    bind!(module, "uv-thread-getcpu", 0, 0, |_args| {
        let rc = native_thread::uv_thread_getcpu();
        luv_result(
            if rc < 0 { Err(UvError(rc)) } else { Ok(rc + 1) },
            &[],
            |cpu| Ok(SteelVal::IntV(cpu as isize)),
        )
    });
    bind!(module, "uv-thread-getname", 1, 1, |args| {
        let mut tid = ThreadHandle::from_steelval(&args[0])?.tid();
        let mut buf = [0u8; 64];
        // SAFETY: `buf` is a 64-byte writable buffer; `uv_thread_getname` NUL-terminates it on success.
        let rc = unsafe {
            native_thread::uv_thread_getname(&raw mut tid, buf.as_mut_ptr().cast(), buf.len())
        };
        luv_result(if rc < 0 { Err(UvError(rc)) } else { Ok(()) }, &[], |()| {
            // SAFETY: `uv_thread_getname` NUL-terminated `buf`.
            let name = unsafe { CStr::from_ptr(buf.as_ptr().cast()) };
            Ok(string(name))
        })
    });
    bind!(module, "uv-thread-setname", 1, 1, |args| {
        let name = path(&args[0])?;
        // SAFETY: `name` is a live NUL-terminated C string.
        let rc = unsafe { native_thread::uv_thread_setname(name.as_ptr().cast()) };
        luv_result(if rc < 0 { Err(UvError(rc)) } else { Ok(()) }, &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });

    // --- Semaphores ---
    bind!(module, "uv-new-sem", 0, 1, |args| {
        let val = match args.first() {
            Some(v) if !absent(v) => {
                let n: i64 = integer(v)?;
                if n < 0 {
                    return Err(invalid("value must be >= 0"));
                }
                n as u32
            }
            _ => 0,
        };
        luv_result(sem_new(val), &[], IntoSteelVal::into_steelval)
    });
    bind!(module, "uv-sem-post", 1, 1, |args| {
        sem_post_impl(&SemHandle::from_steelval(&args[0])?);
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-sem-wait", 1, 1, |args| {
        sem_wait_impl(&SemHandle::from_steelval(&args[0])?);
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-sem-trywait", 1, 1, |args| {
        Ok(SteelVal::BoolV(sem_trywait_impl(
            &SemHandle::from_steelval(&args[0])?,
        )))
    });
}
