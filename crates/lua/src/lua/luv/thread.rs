//! Rust `luv` OS threads and semaphores (`thread.c`, `synch.c`).

use core::ffi::c_void;
use core::ptr;
use std::sync::{Condvar, Mutex};

use crate::ffi::libuv;
use crate::lua::converter::State;
use crate::runtime_rs::uv::native::thread as native_thread;

use super::posix as libc;
use super::thread_arg::{
    ThreadArg, capture_args, clear_pushed_userdata, push_args, raise_arg_error, release_parent_refs,
};
use super::work::dump_lua_function;
use super::{HandleKind, LuaRef, LuvStack, NOREF, OwnedUvStorage, REGISTRY, SafeMethod};

const THREAD_MT: &core::ffi::CStr = c"uv_thread";
const SEM_MT: &core::ffi::CStr = c"uv_sem";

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

#[repr(C)]
struct ThreadOptions {
    flags: u32,
    stack_size: usize,
}

struct ThreadStart {
    code: Vec<u8>,
    args: Vec<ThreadArg>,
    notify: *mut c_void,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct ThreadHandle {
    tid: usize,
}

struct ThreadNotify {
    handle: usize,
    thread: *mut ThreadHandle,
    owner_l: *mut State,
    thread_ref: LuaRef,
    parent_refs: Vec<LuaRef>,
    _storage: OwnedUvStorage,
}

// SAFETY: Only the owner loop accesses the Lua userdata and its registry refs.
// thread_ref roots the userdata until the notification closes.
unsafe impl Send for ThreadNotify {}

static NOTIFICATIONS: Mutex<Vec<ThreadNotify>> = Mutex::new(Vec::new());

pub(super) fn is_notification(raw: *mut c_void) -> bool {
    NOTIFICATIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|entry| entry.handle == raw.addr())
}

unsafe extern "C" fn thread_notify_close_cb(raw: *mut c_void) {
    // SAFETY: `raw` is backed by `ThreadNotify::_storage` from `luv_new_thread` and runs on `owner_l`'s loop.
    unsafe {
        let entry = {
            let mut notifications = NOTIFICATIONS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let found = notifications
                .iter()
                .position(|entry| entry.handle == raw.addr());
            found.map(|index| notifications.swap_remove(index))
        };
        if let Some(n) = entry {
            if !n.thread.is_null() && (*n.thread).tid != 0 {
                native_thread::uv_thread_join(&raw mut (*n.thread).tid);
                (*n.thread).tid = 0;
            }
            let s = LuvStack::from_raw(n.owner_l);
            release_parent_refs(s, &n.parent_refs);
            if n.thread_ref != NOREF {
                s.inner().unref_registry(REGISTRY, n.thread_ref);
            }
        }
    }
}

unsafe extern "C" fn thread_exit_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_async_t` notify handle; closing triggers `thread_notify_close_cb`.
    unsafe {
        if libuv::uv_is_closing(raw) == 0 {
            libuv::uv_close(raw, Some(thread_notify_close_cb));
        }
    }
}

fn check_thread(s: LuvStack, index: i32) -> *mut ThreadHandle {
    s.inner().check_udata(index, THREAD_MT).cast()
}

fn check_thread_tid(s: LuvStack, index: i32) -> usize {
    let _ = check_thread(s, index);
    s.inner()
        .read_copy_userdata::<ThreadHandle>(index)
        .map_or(0, |th| th.tid)
}

/// Returns the thread handle at `index`, or raises `ESRCH` once its native ID was released.
///
/// `join`, `detach`, and the exit notification clear `tid` to 0. Passing that 0 (or the
/// stale ID) to `pthread_join`/`pthread_detach`/`pthread_*sched*`/`pthread_*affinity_np` is
/// undefined: macOS returns `ESRCH`, glibc dereferences the descriptor and faults.
fn check_live_thread_tid(s: LuvStack, index: i32) -> Result<usize, i32> {
    let tid = check_thread_tid(s, index);
    if tid == 0 {
        return Err(s.push_error(-libc::ESRCH));
    }
    Ok(tid)
}

fn check_live_thread(s: LuvStack, index: i32) -> Result<*mut ThreadHandle, i32> {
    let _ = check_live_thread_tid(s, index)?;
    Ok(check_thread(s, index))
}

fn new_thread_userdata(s: LuvStack, id: usize) -> *mut ThreadHandle {
    let thread = s.inner().push_copy_userdata(ThreadHandle { tid: id });
    s.get_registry_field(THREAD_MT);
    s.set_metatable(-2);
    thread
}

fn luv_thread_tostring(s: LuvStack) -> i32 {
    let tid = check_thread_tid(s, 1);
    let formatted = format!("uv_thread_t: {:p}", tid as *const c_void);
    s.push_bytes(formatted.as_bytes());
    1
}

fn luv_thread_gc(s: LuvStack) -> i32 {
    let _ = check_thread(s, 1);
    0
}

unsafe extern "C" fn run_thread(start: *mut c_void) {
    // SAFETY: Successful uv_thread_create_ex transfers the Box to this thread.
    // The owner loop keeps the notify handle alive until this worker signals it.
    unsafe {
        let start = Box::from_raw(start.cast::<ThreadStart>());
        let vm = super::hooks::WorkerVm::acquire();
        if let Some(vm) = vm.as_ref() {
            let l = vm.state();
            let s = LuvStack::from_lua(vm.stack());
            if s.inner().load_buffer(&start.code, c"=thread") == 0 {
                let (nargs, cloned) = push_args(s, &start.args);
                if let Some(pcall) = super::with_ctx(s, |ctx| ctx.thread_pcall) {
                    pcall(l, nargs, 0, 0);
                }
                clear_pushed_userdata(s, &cloned);
            } else {
                let message = String::from_utf8_lossy(s.bytes_at(-1));
                eprintln!("Uncaught Error in thread: {message}");
            }
        }
        libuv::uv_async_send(start.notify);
    }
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
    let Ok(code) = dump_lua_function(s, cbidx) else {
        s.raise_error("Error: unable to dump given function");
    };
    let captured = match capture_args(s, cbidx + 1, top, true) {
        Ok(c) => c,
        Err((ty, pos)) => {
            drop(code);
            raise_arg_error(s, ty, pos);
        }
    };
    let (loop_, owner_l) = super::with_ctx(s, |ctx| (ctx.loop_, ctx.state));
    let thread = new_thread_userdata(s, 0);
    let mut notify_storage =
        OwnedUvStorage::new_zeroed(libuv::uv_handle_size(HandleKind::Async as i32));
    let notify_raw = notify_storage.as_mut_ptr();
    // SAFETY: `loop_` is live, `thread` is the freshly pushed `ThreadHandle` userdata,
    // `notify_raw` is backed by `notify_storage`, and `args` transfers to `run_thread` on success.
    let spawn_result: Result<OwnedUvStorage, i32> = unsafe {
        let init_rc = libuv::uv_async_init(loop_, notify_raw, thread_exit_cb);
        if init_rc < 0 {
            Err(init_rc)
        } else {
            // Leave libuv handle data NULL so `loop_gc` walk can safely close/free without `HandleData`.
            libuv::uv_handle_set_data(notify_raw, ptr::null_mut());
            let args = Box::into_raw(Box::new(ThreadStart {
                code,
                args: captured.args,
                notify: notify_raw,
            }));
            let status = native_thread::uv_thread_create_ex(
                &raw mut (*thread).tid,
                (&raw const options).cast(),
                run_thread,
                args.cast(),
            );
            if status < 0 {
                drop(Box::from_raw(args));
                NOTIFICATIONS
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(ThreadNotify {
                        handle: notify_raw.addr(),
                        thread: ptr::null_mut(),
                        owner_l,
                        thread_ref: NOREF,
                        parent_refs: Vec::new(),
                        _storage: notify_storage,
                    });
                libuv::uv_close(notify_raw, Some(thread_notify_close_cb));
                Err(status)
            } else {
                Ok(notify_storage)
            }
        }
    };
    let notify_storage = match spawn_result {
        Ok(storage) => storage,
        Err(status) => {
            release_parent_refs(s, &captured.parent_refs);
            return s.push_error(status);
        }
    };
    s.push_value(-1);
    let thread_ref = s.ref_registry();

    NOTIFICATIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(ThreadNotify {
            handle: notify_raw.addr(),
            thread,
            owner_l,
            thread_ref,
            parent_refs: captured.parent_refs,
            _storage: notify_storage,
        });
    1
}

fn luv_thread_self(s: LuvStack) -> i32 {
    new_thread_userdata(s, native_thread::uv_thread_self());
    1
}

fn luv_thread_equal(s: LuvStack) -> i32 {
    let left = check_thread_tid(s, 1);
    let right = check_thread_tid(s, 2);
    s.push_bool(left == right);
    1
}

fn finish_thread(s: LuvStack, detach: bool) -> i32 {
    let th = match check_live_thread(s, 1) {
        Ok(th) => th,
        Err(ret) => return ret,
    };
    // SAFETY: Lua checks the `ThreadHandle`; `check_live_thread` rejects a released ID
    // before it reaches `pthread_join`/`pthread_detach`.
    unsafe {
        let status = if detach {
            native_thread::uv_thread_detach(&raw mut (*th).tid)
        } else {
            native_thread::uv_thread_join(&raw mut (*th).tid)
        };
        if status < 0 {
            return s.push_error(status);
        }
        (*th).tid = 0;
    }
    s.push_bool(true);
    1
}

fn luv_thread_join(s: LuvStack) -> i32 {
    finish_thread(s, false)
}

fn luv_thread_detach(s: LuvStack) -> i32 {
    finish_thread(s, true)
}

fn call_live_thread_op<A>(s: LuvStack, arg: A, op: unsafe fn(usize, A) -> i32) -> Result<(), i32> {
    let tid = check_live_thread_tid(s, 1)?;
    // SAFETY: `check_live_thread_tid` validated `tid` as a live `uv_thread` ID.
    let ret = unsafe { op(tid, arg) };
    if ret < 0 {
        return Err(s.push_error(ret));
    }
    Ok(())
}

fn call_live_thread_buf_op<T>(
    s: LuvStack,
    buf: &mut [T],
    op: unsafe fn(*mut usize, *mut T, usize) -> i32,
) -> Result<(), i32> {
    let mut tid = check_live_thread_tid(s, 1)?;
    // SAFETY: `check_live_thread_tid` validated `tid` and `buf` has `buf.len()` writable elements.
    let ret = unsafe { op(&mut tid, buf.as_mut_ptr(), buf.len()) };
    if ret < 0 {
        return Err(s.push_error(ret));
    }
    Ok(())
}

fn luv_thread_getpriority(s: LuvStack) -> i32 {
    let mut prio = 0i32;
    if let Err(ret) = call_live_thread_op(s, &raw mut prio, native_thread::uv_thread_getpriority) {
        return ret;
    }
    s.push_integer(prio as isize);
    1
}

fn luv_thread_setpriority(s: LuvStack) -> i32 {
    let prio = s.check_integer(2) as i32;
    if let Err(ret) = call_live_thread_op(s, prio, native_thread::uv_thread_setpriority) {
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
    if let Err(ret) = check_live_thread_tid(s, 1) {
        return ret;
    }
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
        s.arg_error(2, c"cpumask size too small");
    };
    let mut mask = vec![0u8; mask_len];
    if let Err(ret) = call_live_thread_buf_op(s, &mut mask, native_thread::uv_thread_getaffinity) {
        return ret;
    }
    push_cpumask_table(s, &mask);
    1
}

fn luv_thread_setaffinity(s: LuvStack) -> i32 {
    let mut tid = match check_live_thread_tid(s, 1) {
        Ok(tid) => tid,
        Err(ret) => return ret,
    };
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
    let old_ptr = if get_old {
        old_mask.as_mut_ptr()
    } else {
        ptr::null_mut()
    };
    // SAFETY: `check_live_thread_tid` validated `tid` as a live `uv_thread` ID and `mask`/`old_mask` have `mask_size` bytes.
    let ret = unsafe {
        native_thread::uv_thread_setaffinity(&mut tid, mask.as_mut_ptr(), old_ptr, mask_size)
    };
    if ret < 0 {
        return s.push_error(ret);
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
    let mut buf = [0 as core::ffi::c_char; 64];
    if let Err(ret) = call_live_thread_buf_op(s, &mut buf, native_thread::uv_thread_getname) {
        return ret;
    }
    let bytes: [u8; 64] = buf.map(|c| c as u8);
    let nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    s.push_bytes(&bytes[..nul]);
    1
}

fn luv_thread_setname(s: LuvStack) -> i32 {
    s.push_result(super::misc::cstr_status(
        s,
        native_thread::uv_thread_setname,
    ))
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
        s.check_integer(1)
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
