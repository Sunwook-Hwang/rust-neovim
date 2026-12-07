//! Rust `luv` OS threads and semaphores (`thread.c`, `synch.c`).

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use std::sync::Mutex;

use crate::ffi::{libc_ext, libuv, luajit};
use crate::lua::converter::State;
use crate::runtime_rs::uv::native::thread as native_thread;

use super::posix as libc;
use super::thread_arg::{
    ThreadArg, capture_args, clear_pushed_userdata, push_args, raise_arg_error, release_parent_refs,
};
use super::work::dump_lua_function;
use super::{HandleKind, LuaRef, LuvStack, NOREF, REGISTRY, SafeMethod, context};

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
    // SAFETY: `raw` was allocated by `libc_ext::malloc` in `luv_new_thread` and runs on `owner_l`'s loop.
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
        libc_ext::free(raw);
        if let Some(n) = entry {
            if (*n.thread).tid != 0 {
                native_thread::uv_thread_join(&raw mut (*n.thread).tid);
                (*n.thread).tid = 0;
            }
            release_parent_refs(n.owner_l, &n.parent_refs);
            if n.thread_ref != NOREF {
                luajit::luaL_unref(n.owner_l, REGISTRY, n.thread_ref);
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

unsafe fn check_thread(l: *mut State, index: i32) -> *mut ThreadHandle {
    // SAFETY: The caller provides a live Lua state with the thread metatable registered.
    unsafe { luajit::luaL_checkudata(l, index, THREAD_MT.as_ptr().cast()).cast() }
}

/// Returns the thread handle at `index`, or raises `ESRCH` once its native ID was released.
///
/// `join`, `detach`, and the exit notification clear `tid` to 0. Passing that 0 (or the
/// stale ID) to `pthread_join`/`pthread_detach`/`pthread_*sched*`/`pthread_*affinity_np` is
/// undefined: macOS returns `ESRCH`, glibc dereferences the descriptor and faults.
unsafe fn check_live_thread(s: LuvStack, index: i32) -> Result<*mut ThreadHandle, i32> {
    // SAFETY: The caller provides a live Lua state with the thread metatable registered.
    unsafe {
        let th = check_thread(s.raw(), index);
        if (*th).tid == 0 {
            return Err(s.push_error(-libc::ESRCH));
        }
        Ok(th)
    }
}

unsafe fn new_thread_userdata(s: LuvStack, id: usize) -> *mut ThreadHandle {
    // SAFETY: Lua owns the userdata and provides storage aligned for `ThreadHandle`.
    let thread = unsafe {
        let thread =
            luajit::lua_newuserdata(s.raw(), size_of::<ThreadHandle>()).cast::<ThreadHandle>();
        thread.write(ThreadHandle { tid: id });
        thread
    };
    s.get_registry_field(THREAD_MT);
    s.set_metatable(-2);
    thread
}

fn luv_thread_tostring(s: LuvStack) -> i32 {
    // SAFETY: Lua checks the live thread userdata and formats the ID without dereferencing it.
    unsafe {
        let tid = (*check_thread(s.raw(), 1)).tid;
        luajit::lua_pushfstring(
            s.raw(),
            c"uv_thread_t: %p".as_ptr().cast(),
            tid as *const c_void,
        );
    }
    1
}

fn luv_thread_gc(s: LuvStack) -> i32 {
    // SAFETY: The thread's notification owns cleanup; Lua owns the numeric ID storage.
    unsafe { check_thread(s.raw(), 1) };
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
            if luajit::luaL_loadbuffer(
                l,
                start.code.as_ptr(),
                start.code.len(),
                c"=thread".as_ptr().cast(),
            ) == 0
            {
                let (nargs, cloned) = push_args(l, &start.args);
                let ctx = context(l);
                if let Some(pcall) = (*ctx).thread_pcall {
                    pcall(l, nargs, 0, 0);
                }
                clear_pushed_userdata(l, &cloned);
            } else {
                let message = luajit::lua_tolstring(l, -1, ptr::null_mut());
                libc_ext::fprintf(
                    libc_ext::stderr,
                    c"Uncaught Error in thread: %s\n".as_ptr().cast(),
                    message,
                );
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
    // SAFETY: Lua owns the thread userdata; `notify_raw` is an initialized `uv_async_t`
    // and `args` is transferred to `run_thread` on success.
    unsafe {
        let Ok(code) = dump_lua_function(s.raw(), cbidx) else {
            s.raise_error("Error: unable to dump given function");
        };
        let captured = match capture_args(s.raw(), cbidx + 1, top, true) {
            Ok(c) => c,
            Err((ty, pos)) => {
                drop(code);
                return raise_arg_error(s.raw(), ty, pos);
            }
        };
        let ctx = context(s.raw());
        let thread = new_thread_userdata(s, 0);
        let notify_raw = libc_ext::malloc(libuv::uv_handle_size(HandleKind::Async as i32));
        if notify_raw.is_null() {
            release_parent_refs(s.raw(), &captured.parent_refs);
            return s.push_error(-libc::ENOMEM);
        }
        let init_rc = libuv::uv_async_init((*ctx).loop_, notify_raw, thread_exit_cb);
        if init_rc < 0 {
            libc_ext::free(notify_raw);
            release_parent_refs(s.raw(), &captured.parent_refs);
            return s.push_error(init_rc);
        }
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
            release_parent_refs(s.raw(), &captured.parent_refs);
            libuv::uv_close(notify_raw, Some(thread_notify_close_cb));
            return s.push_error(status);
        }
        s.push_value(-1);
        let thread_ref = s.ref_registry();

        NOTIFICATIONS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(ThreadNotify {
                handle: notify_raw.addr(),
                thread,
                owner_l: (*ctx).state,
                thread_ref,
                parent_refs: captured.parent_refs,
            });
    }
    1
}

fn luv_thread_self(s: LuvStack) -> i32 {
    // SAFETY: Lua owns the resulting userdata and native_thread returns this thread's ID.
    unsafe { new_thread_userdata(s, native_thread::uv_thread_self()) };
    1
}

fn luv_thread_equal(s: LuvStack) -> i32 {
    // SAFETY: Both argument types are checked before native_thread reads the native IDs.
    let eq = unsafe {
        let left = &raw const (*check_thread(s.raw(), 1)).tid;
        let right = &raw const (*check_thread(s.raw(), 2)).tid;
        native_thread::uv_thread_equal(left, right) != 0
    };
    s.push_bool(eq);
    1
}

fn finish_thread(s: LuvStack, detach: bool) -> i32 {
    // SAFETY: Lua checks the `ThreadHandle`; `check_live_thread` rejects a released ID
    // before it reaches `pthread_join`/`pthread_detach`.
    unsafe {
        let th = match check_live_thread(s, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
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

fn luv_thread_getpriority(s: LuvStack) -> i32 {
    let mut prio = 0i32;
    // SAFETY: `s.raw()` is a live Lua state with a `uv_thread` userdata at index 1.
    let ret = unsafe {
        let th = match check_live_thread(s, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        native_thread::uv_thread_getpriority((*th).tid, &mut prio)
    };
    if ret < 0 {
        return s.push_error(ret);
    }
    s.push_integer(prio as isize);
    1
}

fn luv_thread_setpriority(s: LuvStack) -> i32 {
    let prio = s.check_integer(2) as i32;
    // SAFETY: `s.raw()` is a live Lua state with a `uv_thread` userdata at index 1.
    let ret = unsafe {
        let th = match check_live_thread(s, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        native_thread::uv_thread_setpriority((*th).tid, prio)
    };
    if ret < 0 {
        return s.push_error(ret);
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
    // SAFETY: `s.raw()` is a live Lua state with a `uv_thread` userdata at index 1.
    let ret = unsafe {
        let th = match check_live_thread(s, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        native_thread::uv_thread_getaffinity(&raw mut (*th).tid, mask.as_mut_ptr(), mask.len())
    };
    if ret < 0 {
        return s.push_error(ret);
    }
    push_cpumask_table(s, &mask);
    1
}

fn luv_thread_setaffinity(s: LuvStack) -> i32 {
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
    // SAFETY: `s.raw()` is a live Lua state with `uv_thread` at 1 and valid mask buffers.
    let ret = unsafe {
        let th = match check_live_thread(s, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        native_thread::uv_thread_setaffinity(
            &raw mut (*th).tid,
            mask.as_mut_ptr(),
            old_ptr,
            mask_size,
        )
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
    let mut buf = [0u8; 64];
    // SAFETY: `s.raw()` is a live Lua state with a `uv_thread` userdata at index 1.
    let ret = unsafe {
        let th = match check_live_thread(s, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        native_thread::uv_thread_getname(&raw mut (*th).tid, buf.as_mut_ptr().cast(), buf.len())
    };
    if ret < 0 {
        return s.push_error(ret);
    }
    let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    s.push_bytes(&buf[..nul]);
    1
}

fn luv_thread_setname(s: LuvStack) -> i32 {
    let mut len = 0usize;
    // SAFETY: `luaL_checklstring` returns a NUL-terminated Lua string rooted on the stack.
    let status = unsafe {
        let name = luajit::luaL_checklstring(s.raw(), 1, &mut len);
        native_thread::uv_thread_setname(name.cast())
    };
    s.push_result(status)
}

// Conservative opaque buffer large enough for `uv_sem_t` on macOS/Linux/Windows.
// Heap-boxed so cross-thread userdata byte copies share the exact same `uv_sem_t` pointer.
#[repr(C, align(8))]
struct SemStorage([u8; 64]);

fn luv_new_sem(s: LuvStack) -> i32 {
    let val = if s.get_top() >= 1 && s.type_at(1) > 0 {
        s.check_integer(1)
    } else {
        0
    };
    let Ok(initial) = validate_sem_initial_value(val) else {
        s.arg_error(1, c"value must be >= 0");
    };
    // SAFETY: `SemStorage` is heap-boxed and owned by the new `uv_sem` userdata.
    unsafe {
        let storage = Box::into_raw(Box::new(SemStorage([0u8; 64])));
        let ret = native_thread::uv_sem_init(storage.cast(), initial);
        if ret < 0 {
            let _ = Box::from_raw(storage);
            return s.push_error(ret);
        }
        let ud = luajit::lua_newuserdata(s.raw(), size_of::<*mut SemStorage>())
            .cast::<*mut SemStorage>();
        ud.write(storage);
    }
    s.get_registry_field(SEM_MT);
    s.set_metatable(-2);
    1
}

fn luv_sem_gc(s: LuvStack) -> i32 {
    // SAFETY: `s.raw()` is a live Lua state with an owning `uv_sem` userdata at index 1.
    unsafe {
        let ud =
            luajit::luaL_checkudata(s.raw(), 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        if !(*ud).is_null() {
            native_thread::uv_sem_destroy((*ud).cast());
            let _ = Box::from_raw(*ud);
            *ud = ptr::null_mut();
        }
    }
    0
}

fn luv_sem_post(s: LuvStack) -> i32 {
    // SAFETY: `s.raw()` is a live Lua state with `uv_sem` userdata at index 1.
    unsafe {
        let ud =
            luajit::luaL_checkudata(s.raw(), 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        if !(*ud).is_null() {
            native_thread::uv_sem_post((*ud).cast());
        }
    }
    0
}

fn luv_sem_wait(s: LuvStack) -> i32 {
    // SAFETY: `s.raw()` is a live Lua state with `uv_sem` userdata at index 1.
    unsafe {
        let ud =
            luajit::luaL_checkudata(s.raw(), 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        if !(*ud).is_null() {
            native_thread::uv_sem_wait((*ud).cast());
        }
    }
    0
}

fn luv_sem_trywait(s: LuvStack) -> i32 {
    // SAFETY: `s.raw()` is a live Lua state with `uv_sem` userdata at index 1.
    let ret = unsafe {
        let ud =
            luajit::luaL_checkudata(s.raw(), 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        if (*ud).is_null() {
            -libc::EINVAL
        } else {
            native_thread::uv_sem_trywait((*ud).cast())
        }
    };
    s.push_bool(ret == 0);
    1
}

#[cfg(test)]
mod thread_safe_tests {
    use super::{validate_cpumask_size, validate_sem_initial_value};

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
