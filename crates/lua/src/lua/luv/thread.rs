//! Rust `luv` OS threads and semaphores (`thread.c`, `synch.c`).

use core::cell::OnceCell;
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, RwLock};

use crate::runtime_rs::uv::native::thread as native_thread;

use super::native::{self as uv, Async, Closed, HandleStorage, Native};
use super::posix as libc;
use super::thread_arg::{
    capture_args, clear_pushed_userdata, push_args, raise_arg_error, release_parent_refs,
};
use super::work::dump_lua_function;
use super::{Ctx, LuaRef, LuvStack, NOREF, REGISTRY, SafeMethod};

const THREAD_MT: &core::ffi::CStr = c"uv_thread";
const SEM_MT: &core::ffi::CStr = c"uv_sem";
const EDEADLK: i32 = if cfg!(target_os = "macos") { 11 } else { 35 };

/// Pure Safe Rust validation for `thread_getaffinity` requested cpumask size.
pub(super) fn validate_cpumask_size(
    requested: Option<i32>,
    default_size: i32,
) -> Result<usize, ()> {
    let size = requested.unwrap_or(default_size);
    if size < default_size || size < 0 {
        Err(())
    } else {
        Ok(size as usize)
    }
}

/// Pure Safe Rust validation for `new_sem` initial semaphore count.
pub(super) fn validate_sem_initial_value(val: isize) -> Result<u32, ()> {
    if val < 0 { Err(()) } else { Ok(val as u32) }
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_thread", luv_new_thread),
    (c"thread_equal", luv_thread_equal),
    (c"thread_self", luv_thread_self),
    (c"thread_join", luv_thread_join),
    (c"thread_detach", luv_thread_detach),
    (c"thread_getpriority", luv_thread_getpriority),
    (c"thread_setpriority", luv_thread_setpriority),
    (c"thread_getaffinity", luv_thread_getaffinity),
    (c"thread_setaffinity", luv_thread_setaffinity),
    (c"thread_getcpu", luv_thread_getcpu),
    (c"thread_getname", luv_thread_getname),
    (c"thread_setname", luv_thread_setname),
    (c"new_sem", luv_new_sem),
    (c"sem_post", luv_sem_post),
    (c"sem_wait", luv_sem_wait),
    (c"sem_trywait", luv_sem_trywait),
];

const THREAD_METHODS: &[SafeMethod] = &[
    (c"equal", luv_thread_equal),
    (c"join", luv_thread_join),
    (c"detach", luv_thread_detach),
    (c"getpriority", luv_thread_getpriority),
    (c"setpriority", luv_thread_setpriority),
    (c"getaffinity", luv_thread_getaffinity),
    (c"setaffinity", luv_thread_setaffinity),
    (c"getcpu", luv_thread_getcpu),
    (c"setname", luv_thread_setname),
];

const SEM_METHODS: &[SafeMethod] = &[
    (c"post", luv_sem_post),
    (c"wait", luv_sem_wait),
    (c"trywait", luv_sem_trywait),
];

/// Register `uv_thread` and `uv_sem` metatables and module functions.
pub(super) fn register(s: LuvStack) {
    s.new_metatable(THREAD_MT);
    s.set_str_field(c"__name", THREAD_MT.to_bytes());
    s.register_safe_functions(&[
        (c"__gc", luv_thread_gc),
        (c"__eq", luv_thread_equal),
        (c"__tostring", luv_thread_tostring),
    ]);
    s.create_table(0, THREAD_METHODS.len() as i32);
    s.register_safe_functions(THREAD_METHODS);
    s.set_field(-2, c"__index");
    s.set_top(-2);

    s.new_metatable(SEM_MT);
    s.set_str_field(c"__name", SEM_MT.to_bytes());
    s.register_safe_functions(&[(c"__gc", luv_sem_gc)]);
    s.create_table(0, SEM_METHODS.len() as i32);
    s.register_safe_functions(SEM_METHODS);
    s.set_field(-2, c"__index");
    s.set_top(-2);

    s.register_safe_functions(FUNCTIONS);
}

use native_thread::ThreadOptions;

/// What holds for a thread, whichever of its `uv_thread` userdata is asked.
#[derive(Default)]
struct ThreadState {
    detached: AtomicBool,
    ended: AtomicBool,
}

std::thread_local! {
    static OWN_STATE: OnceCell<Arc<ThreadState>> = const { OnceCell::new() };
}

/// How the native thread of a slot is given back.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Finish {
    Join,
    Detach,
    /// The thread ended and nobody asked for it. Its object stays the one of this thread.
    Ended,
}

struct ThreadSlot {
    /// Who the thread is, 0 after a join or a detach.
    tid: AtomicUsize,
    /// Whether the system knows `tid` no more.
    gone: AtomicBool,
    state: Arc<ThreadState>,
    join_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl ThreadSlot {
    fn spawned(
        tid: usize,
        state: Arc<ThreadState>,
        handle: std::thread::JoinHandle<()>,
    ) -> Arc<Self> {
        Arc::new(Self {
            tid: AtomicUsize::new(tid),
            gone: AtomicBool::new(false),
            state,
            join_handle: Mutex::new(Some(handle)),
        })
    }

    fn current(tid: usize) -> Arc<Self> {
        Arc::new(Self {
            tid: AtomicUsize::new(tid),
            gone: AtomicBool::new(false),
            state: OWN_STATE.with(|own| Arc::clone(own.get_or_init(Arc::default))),
            join_handle: Mutex::new(None),
        })
    }

    fn tid(&self) -> usize {
        self.tid.load(Ordering::Acquire)
    }

    /// The thread for the system, 0 when it is over.
    fn live_tid(&self) -> usize {
        if self.gone.load(Ordering::Acquire) {
            0
        } else {
            self.tid()
        }
    }

    fn finish(&self, how: Finish) -> Result<(), i32> {
        let detach = how == Finish::Detach;
        let mut guard = self
            .join_handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let tid = self.live_tid();
        if tid == 0 {
            return Err(-libc::ESRCH);
        }
        if !detach && tid == native_thread::uv_thread_self() {
            return Err(-EDEADLK);
        }
        if self.state.detached.load(Ordering::Acquire) {
            let ended = self.state.ended.load(Ordering::Acquire);
            return Err(if ended { -libc::ESRCH } else { -libc::EINVAL });
        }
        let handle = guard.take();
        if handle.is_none() && !detach {
            return Err(-libc::ESRCH);
        }
        self.gone.store(true, Ordering::Release);
        if how != Finish::Ended {
            self.tid.store(0, Ordering::Release);
        }
        self.state.detached.store(detach, Ordering::Release);
        drop(guard);
        if let Some(handle) = handle {
            if detach {
                drop(handle);
            } else {
                let _ = handle.join();
            }
        }
        Ok(())
    }
}

static NEXT_THREAD_ID: AtomicU64 = AtomicU64::new(1);
static THREAD_HANDLES: OnceLock<RwLock<BTreeMap<u64, Arc<ThreadSlot>>>> = OnceLock::new();

fn thread_handles() -> &'static RwLock<BTreeMap<u64, Arc<ThreadSlot>>> {
    THREAD_HANDLES.get_or_init(|| RwLock::new(BTreeMap::new()))
}

struct ThreadNotify {
    handle: usize,
    thread: Option<Arc<ThreadSlot>>,
    owner_ctx: Ctx,
    thread_ref: LuaRef,
    parent_refs: Vec<LuaRef>,
    storage: Arc<HandleStorage>,
}

static NOTIFICATIONS: Mutex<Vec<ThreadNotify>> = Mutex::new(Vec::new());

pub(super) fn is_notification(raw: *mut c_void) -> bool {
    NOTIFICATIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|entry| entry.handle == raw.addr())
}

extern "C-unwind" fn thread_notify_close_cb(closed: Closed<'_>) {
    let entry = {
        let mut notifications = NOTIFICATIONS.lock().unwrap_or_else(PoisonError::into_inner);
        let found = notifications
            .iter()
            .position(|entry| entry.handle == closed.as_ptr().addr());
        found.map(|index| notifications.swap_remove(index))
    };
    if let Some(n) = entry {
        n.storage.mark_closed(closed);
        if let Some(thread) = &n.thread {
            let _ = thread.finish(Finish::Ended);
        }
        let s = n.owner_ctx.get().state;
        release_parent_refs(s, &n.parent_refs);
        if n.thread_ref != NOREF {
            s.inner().unref_registry(REGISTRY, n.thread_ref);
        }
    }
}

extern "C-unwind" fn thread_exit_cb(handle: Native<'_, Async>) {
    if let Some(open) = handle.any().open() {
        uv::uv_close(open, thread_notify_close_cb);
    }
}

fn check_thread_id(s: LuvStack, index: i32) -> u64 {
    let _ = s.inner().check_udata(index, THREAD_MT);
    s.inner().read_copy_userdata::<u64>(index).unwrap_or(0)
}

fn check_thread_slot(s: LuvStack, index: i32) -> Option<Arc<ThreadSlot>> {
    let id = check_thread_id(s, index);
    thread_handles()
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&id)
        .cloned()
}

fn check_thread_tid(s: LuvStack, index: i32) -> usize {
    check_thread_slot(s, index).map_or(0, |slot| slot.tid())
}

/// Returns the thread ID at `index`, or raises `ESRCH` once its native ID was released.
///
/// `join`, `detach`, and the exit notification release it. Passing 0 (or the stale ID) to `pthread_*sched*`/`pthread_*affinity_np` is undefined: macOS returns `ESRCH`,
/// glibc dereferences the descriptor and faults.
fn check_live_thread_tid(s: LuvStack, index: i32) -> Result<usize, i32> {
    let tid = check_thread_slot(s, index).map_or(0, |slot| slot.live_tid());
    if tid == 0 {
        return Err(s.push_error(-libc::ESRCH));
    }
    Ok(tid)
}

fn new_thread_userdata(s: LuvStack, slot: Arc<ThreadSlot>) {
    let id = NEXT_THREAD_ID.fetch_add(1, Ordering::Relaxed);
    thread_handles()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id, slot);
    let _ = s.inner().push_copy_userdata(id);
    s.get_registry_field(THREAD_MT);
    s.set_metatable(-2);
}

fn luv_thread_tostring(s: LuvStack) -> i32 {
    match check_thread_tid(s, 1) {
        0 => s.push_bytes(b"uv_thread_t: NULL"),
        tid => s.push_bytes(format!("uv_thread_t: {tid:#x}").as_bytes()),
    }
    1
}

fn luv_thread_gc(s: LuvStack) -> i32 {
    let id = check_thread_id(s, 1);
    thread_handles()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&id);
    0
}

/// The stack of a new thread. Without a size libuv takes the limit of the process (`RLIMIT_STACK`),
/// 8 MiB unless somebody changed it; the default of Rust is a quarter of that.
fn requested_stack_size(opts: &ThreadOptions) -> usize {
    const DEFAULT: usize = 8 << 20;
    const PAGE_SIZE: usize = 16384;
    const MIN_STACK: usize = 65536;
    if (opts.flags & 1) == 0 || opts.stack_size == 0 {
        return DEFAULT;
    }
    // As in libuv a size that is too large wraps around: -1 is the smallest stack.
    let rounded = opts.stack_size.wrapping_add(PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    rounded.max(MIN_STACK)
}

fn parse_thread_options(s: LuvStack) -> (i32, ThreadOptions) {
    let mut cbidx = 1i32;
    let mut options = ThreadOptions {
        flags: 0,
        stack_size: 0,
    };
    if s.type_at(1) == 5 {
        cbidx = 2;
        s.get_field(1, c"stack_size");
        if s.is_number(-1) {
            options.flags = 1;
            options.stack_size = s.to_integer(-1) as usize;
        } else if s.type_at(-1) != 0 {
            s.arg_error(1, c"stack_size option must be a number if set");
        }
        s.set_top(-2);
    }
    (cbidx, options)
}

fn luv_new_thread(s: LuvStack) -> i32 {
    let (cbidx, options) = parse_thread_options(s);
    let top = s.get_top();
    let code = dump_lua_function(s, cbidx);
    let captured = match capture_args(s, cbidx + 1, top, true) {
        Ok(c) => c,
        Err((ty, pos)) => {
            drop(code);
            raise_arg_error(s, ty, pos);
        }
    };
    let owner_ctx = super::context(s);
    let loop_ = owner_ctx.get().open_loop(s);
    let notify_storage =
        match HandleStorage::init::<Async>(|fresh| uv::uv_async_init(loop_, fresh, thread_exit_cb))
        {
            Ok(storage) => Arc::new(storage),
            Err(status) => {
                release_parent_refs(s, &captured.parent_refs);
                return s.push_error(status);
            }
        };
    // Leave libuv handle data NULL so `loop_gc` walk can safely close/free without `HandleData`.
    uv::uv_handle_set_data(notify_storage.as_native::<Async>().any(), ptr::null_mut());
    let notify_addr = notify_storage.as_ptr().addr();

    let tid_ready = Arc::new((Mutex::new(None::<usize>), Condvar::new()));
    let worker_tid = Arc::clone(&tid_ready);
    let worker_notify = Arc::clone(&notify_storage);
    let worker_args = captured.args;
    let state = Arc::new(ThreadState::default());
    let worker_state = Arc::clone(&state);

    let builder = std::thread::Builder::new().stack_size(requested_stack_size(&options));
    let join_handle = match builder.spawn(move || {
        let tid = native_thread::uv_thread_self();
        {
            let (lock, cv) = &*worker_tid;
            *lock.lock().unwrap_or_else(PoisonError::into_inner) = Some(tid);
            cv.notify_one();
        }
        OWN_STATE.with(|own| _ = own.set(Arc::clone(&worker_state)));
        let vm = super::hooks::WorkerVm::acquire();
        if let Some(vm) = vm.as_ref() {
            let s = LuvStack::from_lua(vm.stack());
            if s.inner().load_buffer(&code, c"=thread") == 0 {
                let (nargs, cloned) = push_args(s, &worker_args);
                if let Some(pcall) = super::with_ctx(s, |ctx| ctx.thread_pcall) {
                    pcall(s.inner(), nargs, 0, 0);
                }
                super::clear_thread_ended(s.inner());
                clear_pushed_userdata(s, &cloned);
            } else {
                let message = String::from_utf8_lossy(s.bytes_at(-1));
                eprintln!("Uncaught Error in thread: {message}");
            }
        }
        drop(vm);
        worker_state.ended.store(true, Ordering::Release);
        uv::uv_async_send(worker_notify.as_native::<Async>());
    }) {
        Ok(handle) => handle,
        Err(err) => {
            let status = err.raw_os_error().map_or(-libc::ENOMEM, |e| -e);
            let close_target = Arc::clone(&notify_storage);
            NOTIFICATIONS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(ThreadNotify {
                    handle: notify_addr,
                    thread: None,
                    owner_ctx,
                    thread_ref: NOREF,
                    parent_refs: Vec::new(),
                    storage: notify_storage,
                });
            if let Some(open) = close_target.as_native::<Async>().any().open() {
                uv::uv_close(open, thread_notify_close_cb);
            }
            release_parent_refs(s, &captured.parent_refs);
            return s.push_error(status);
        }
    };

    let tid = {
        let (lock, cv) = &*tid_ready;
        let mut guard = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while guard.is_none() {
            guard = cv.wait(guard).unwrap_or_else(PoisonError::into_inner);
        }
        guard.unwrap_or(0)
    };

    let slot = ThreadSlot::spawned(tid, state, join_handle);
    new_thread_userdata(s, Arc::clone(&slot));
    s.push_value(-1);
    let thread_ref = s.ref_registry();

    NOTIFICATIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(ThreadNotify {
            handle: notify_addr,
            thread: Some(slot),
            owner_ctx,
            thread_ref,
            parent_refs: captured.parent_refs,
            storage: notify_storage,
        });
    1
}

fn luv_thread_self(s: LuvStack) -> i32 {
    new_thread_userdata(s, ThreadSlot::current(native_thread::uv_thread_self()));
    1
}

fn luv_thread_equal(s: LuvStack) -> i32 {
    let left = check_thread_tid(s, 1);
    let right = check_thread_tid(s, 2);
    s.push_bool(left == right);
    1
}

fn finish_thread(s: LuvStack, how: Finish) -> i32 {
    let Some(slot) = check_thread_slot(s, 1) else {
        return s.push_error(-libc::ESRCH);
    };
    if let Err(status) = slot.finish(how) {
        return s.push_error(status);
    }
    s.push_bool(true);
    1
}

fn luv_thread_join(s: LuvStack) -> i32 {
    finish_thread(s, Finish::Join)
}

fn luv_thread_detach(s: LuvStack) -> i32 {
    finish_thread(s, Finish::Detach)
}

fn with_live_thread<R>(
    s: LuvStack,
    index: i32,
    op: impl FnOnce(native_thread::LiveThread<'_>) -> Result<R, i32>,
) -> Result<R, i32> {
    let tid = check_live_thread_tid(s, index)?;
    // SAFETY: `check_live_thread_tid` validated `tid` as a live `uv_thread` ID.
    let thread = unsafe { native_thread::LiveThread::from_raw(tid) };
    op(thread).map_err(|ret| s.push_error(ret))
}

fn luv_thread_getpriority(s: LuvStack) -> i32 {
    let prio = match with_live_thread(s, 1, native_thread::uv_thread_getpriority) {
        Ok(prio) => prio,
        Err(ret) => return ret,
    };
    s.push_integer(prio as isize);
    1
}

fn luv_thread_setpriority(s: LuvStack) -> i32 {
    let _ = check_thread_id(s, 1);
    let prio = s.check_integer(2) as i32;
    if let Err(ret) = with_live_thread(s, 1, |t| native_thread::uv_thread_setpriority(t, prio)) {
        return ret;
    }
    s.push_bool(true);
    1
}

fn push_cpumask_table(s: LuvStack, mask: &[u8]) {
    s.create_table(mask.len() as i32, 0);
    for (i, &b) in mask.iter().enumerate() {
        s.push_bool(b != 0);
        s.raw_seti(-2, (i + 1) as i32);
    }
}

fn luv_thread_getaffinity(s: LuvStack) -> i32 {
    let _ = check_thread_id(s, 1);
    let default_size = native_thread::uv_cpumask_size();
    if default_size < 0 {
        return s.push_error(default_size);
    }
    let requested = if s.get_top() >= 2 && s.type_at(2) > 0 {
        Some(s.check_integer(2) as i32)
    } else {
        None
    };
    let Ok(mask_len) = validate_cpumask_size(requested, default_size) else {
        s.arg_error_bytes(
            2,
            &[format!(
                "cpumask size must be >= {default_size} (from cpumask_size()), got {}",
                requested.unwrap_or(default_size)
            )
            .as_bytes()],
        );
    };
    let mut mask = vec![0u8; mask_len];
    if let Err(ret) = with_live_thread(s, 1, |t| native_thread::uv_thread_getaffinity(t, &mut mask))
    {
        return ret;
    }
    push_cpumask_table(s, &mask);
    1
}

fn luv_thread_setaffinity(s: LuvStack) -> i32 {
    let _ = check_thread_id(s, 1);
    s.check_type(2, 5);
    let get_old = s.to_bool(3);
    let min_size = native_thread::uv_cpumask_size();
    if min_size < 0 {
        return s.push_error(min_size);
    }
    let mask_size = s.obj_len(2).max(min_size as usize);
    let mut mask = vec![0u8; mask_size];
    for (i, slot) in mask.iter_mut().enumerate() {
        s.raw_geti(2, (i + 1) as i32);
        *slot = u8::from(s.to_bool(-1));
        s.set_top(-2);
    }
    let mut old_mask = if get_old {
        vec![0u8; mask_size]
    } else {
        Vec::new()
    };
    if let Err(ret) = with_live_thread(s, 1, |t| {
        native_thread::uv_thread_setaffinity(t, &mask, get_old.then_some(old_mask.as_mut_slice()))
    }) {
        return ret;
    }
    if get_old {
        push_cpumask_table(s, &old_mask);
    } else {
        s.push_bool(true);
    }
    1
}

fn luv_thread_getcpu(s: LuvStack) -> i32 {
    let ret = native_thread::uv_thread_getcpu();
    if ret < 0 {
        return s.push_error(ret);
    }
    s.push_integer((ret + 1) as isize);
    1
}

fn luv_thread_getname(s: LuvStack) -> i32 {
    if check_thread_slot(s, 1).is_none_or(|slot| slot.live_tid() == 0) {
        // Without an error, as in nvim.
        s.push_bytes(b"");
        return 1;
    }
    let mut buf = [0u8; 64];
    let len = match with_live_thread(s, 1, |t| native_thread::uv_thread_getname(t, &mut buf)) {
        Ok(len) => len,
        Err(ret) => return ret,
    };
    s.push_bytes(&buf[..len]);
    1
}

fn luv_thread_setname(s: LuvStack) -> i32 {
    s.push_result(native_thread::uv_thread_setname(s.check_cstr(1)))
}

/// Pure Safe Rust counting semaphore backing `uv.new_sem` / `uv_sem_t`.
/// Stored via `LuaStack::push_boxed` so cross-thread userdata byte copies share the same
/// heap-allocated `RustSem` (`Send + Sync` via `Mutex<u32>` + `Condvar`).
pub(super) struct RustSem {
    count: Mutex<u32>,
    cv: Condvar,
}

impl RustSem {
    pub(super) fn new(initial: u32) -> Self {
        Self {
            count: Mutex::new(initial),
            cv: Condvar::new(),
        }
    }

    pub(super) fn post(&self) {
        let mut guard = self
            .count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = guard.saturating_add(1);
        self.cv.notify_one();
    }

    pub(super) fn wait(&self) {
        let mut guard = self
            .count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *guard == 0 {
            guard = self
                .cv
                .wait(guard)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *guard -= 1;
    }

    pub(super) fn try_wait(&self) -> bool {
        let mut guard = self
            .count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *guard > 0 {
            *guard -= 1;
            true
        } else {
            false
        }
    }
}

fn luv_new_sem(s: LuvStack) -> i32 {
    let val = if s.get_top() >= 1 && s.type_at(1) > 0 {
        s.check_integer(1) as i32 as isize // an `int` in luv
    } else {
        0
    };
    let Ok(initial) = validate_sem_initial_value(val) else {
        s.arg_error(1, c"value must be >= 0");
    };
    s.inner().push_boxed(RustSem::new(initial), SEM_MT);
    1
}

fn luv_sem_gc(s: LuvStack) -> i32 {
    let _ = s.inner().take_boxed::<RustSem>(1, SEM_MT);
    0
}

fn luv_sem_post(s: LuvStack) -> i32 {
    s.inner()
        .with_boxed_ref::<RustSem, _>(1, SEM_MT, RustSem::post);
    0
}

fn luv_sem_wait(s: LuvStack) -> i32 {
    s.inner()
        .with_boxed_ref::<RustSem, _>(1, SEM_MT, RustSem::wait);
    0
}

fn luv_sem_trywait(s: LuvStack) -> i32 {
    let acquired = s
        .inner()
        .with_boxed_ref::<RustSem, _>(1, SEM_MT, RustSem::try_wait)
        .unwrap_or(false);
    s.push_bool(acquired);
    1
}

#[cfg(test)]
mod thread_safe_tests {
    use super::{RustSem, validate_cpumask_size, validate_sem_initial_value};
    use std::sync::Arc;

    #[test]
    fn rust_sem_post_wait_and_trywait_contract() {
        let sem = Arc::new(RustSem::new(1));
        assert!(sem.try_wait());
        assert!(!sem.try_wait());
        sem.post();
        assert!(sem.try_wait());
        assert!(!sem.try_wait());

        let sem_child = Arc::clone(&sem);
        let handle = std::thread::spawn(move || {
            sem_child.post();
        });
        sem.wait();
        handle.join().expect("thread join");
        assert!(!sem.try_wait());
    }

    #[test]
    fn validate_cpumask_size_enforces_default_floor() {
        assert_eq!(validate_cpumask_size(None, 8), Ok(8));
        assert_eq!(validate_cpumask_size(Some(16), 8), Ok(16));
        assert_eq!(validate_cpumask_size(Some(4), 8), Err(()));
        assert_eq!(validate_cpumask_size(None, -1), Err(()));
    }

    #[test]
    fn validate_sem_initial_value_rejects_negative_counts() {
        assert_eq!(validate_sem_initial_value(0), Ok(0));
        assert_eq!(validate_sem_initial_value(5), Ok(5));
        assert_eq!(validate_sem_initial_value(-1), Err(()));
    }
}
