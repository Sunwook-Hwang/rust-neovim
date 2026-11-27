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
use super::{HandleKind, LuaRef, Method, NOREF, REGISTRY, context, error, result};

const THREAD_MT: &core::ffi::CStr = c"uv_thread";
const SEM_MT: &core::ffi::CStr = c"uv_sem";

pub(super) const FUNCTIONS: &[Method] = &[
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

const THREAD_METHODS: &[Method] = &[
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

/// Register `uv_thread` and `uv_sem` metatables and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        super::new_metatable(l, THREAD_MT);
        luajit::lua_pushstring(l, THREAD_MT.as_ptr().cast());
        luajit::lua_setfield(l, -2, c"__name".as_ptr().cast());
        luajit::lua_pushcclosure(l, luv_thread_gc, 0);
        luajit::lua_setfield(l, -2, c"__gc".as_ptr().cast());
        luajit::lua_pushcclosure(l, luv_thread_equal, 0);
        luajit::lua_setfield(l, -2, c"__eq".as_ptr().cast());
        luajit::lua_pushcclosure(l, luv_thread_tostring, 0);
        luajit::lua_setfield(l, -2, c"__tostring".as_ptr().cast());
        luajit::lua_createtable(l, 0, THREAD_METHODS.len() as i32);
        super::register_functions(l, THREAD_METHODS);
        luajit::lua_setfield(l, -2, c"__index".as_ptr().cast());
        luajit::lua_settop(l, -2);

        super::new_metatable(l, SEM_MT);
        luajit::lua_pushstring(l, SEM_MT.as_ptr().cast());
        luajit::lua_setfield(l, -2, c"__name".as_ptr().cast());
        luajit::lua_pushcclosure(l, luv_sem_gc, 0);
        luajit::lua_setfield(l, -2, c"__gc".as_ptr().cast());
        luajit::lua_createtable(l, 0, 3);
        luajit::lua_pushcclosure(l, luv_sem_post, 0);
        luajit::lua_setfield(l, -2, c"post".as_ptr().cast());
        luajit::lua_pushcclosure(l, luv_sem_wait, 0);
        luajit::lua_setfield(l, -2, c"wait".as_ptr().cast());
        luajit::lua_pushcclosure(l, luv_sem_trywait, 0);
        luajit::lua_setfield(l, -2, c"trywait".as_ptr().cast());
        luajit::lua_setfield(l, -2, c"__index".as_ptr().cast());
        luajit::lua_settop(l, -2);

        super::register_functions(l, FUNCTIONS);
    }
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
unsafe fn check_live_thread(l: *mut State, index: i32) -> Result<*mut ThreadHandle, i32> {
    // SAFETY: The caller provides a live Lua state with the thread metatable registered.
    unsafe {
        let th = check_thread(l, index);
        if (*th).tid == 0 {
            return Err(error(l, -libc::ESRCH));
        }
        Ok(th)
    }
}

unsafe fn new_thread_userdata(l: *mut State, id: usize) -> *mut ThreadHandle {
    // SAFETY: Lua owns the userdata and provides storage aligned for `ThreadHandle`.
    unsafe {
        let thread = luajit::lua_newuserdata(l, size_of::<ThreadHandle>()).cast::<ThreadHandle>();
        thread.write(ThreadHandle { tid: id });
        luajit::lua_getfield(l, REGISTRY, THREAD_MT.as_ptr().cast());
        luajit::lua_setmetatable(l, -2);
        thread
    }
}

unsafe extern "C-unwind" fn luv_thread_tostring(l: *mut State) -> i32 {
    // SAFETY: Lua checks the live thread userdata and formats the ID without dereferencing it.
    unsafe {
        let tid = (*check_thread(l, 1)).tid;
        luajit::lua_pushfstring(l, c"uv_thread_t: %p".as_ptr().cast(), tid as *const c_void);
    }
    1
}

unsafe extern "C-unwind" fn luv_thread_gc(l: *mut State) -> i32 {
    // SAFETY: The thread's notification owns cleanup; Lua owns the numeric ID storage.
    unsafe { check_thread(l, 1) };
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

unsafe extern "C-unwind" fn luv_new_thread(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; optional arg 1 is `{ stack_size? }`, next is fn/string, rest args.
    unsafe {
        let ctx = context(l);
        let mut cbidx = 1i32;
        let mut options = ThreadOptions {
            flags: 0,
            stack_size: 0,
        };

        if luajit::lua_type(l, 1) == 5 {
            cbidx = 2;
            luajit::lua_getfield(l, 1, c"stack_size".as_ptr().cast());
            if luajit::lua_isnumber(l, -1) != 0 {
                options.flags = 1;
                options.stack_size = luajit::lua_tointeger(l, -1) as usize;
            } else if luajit::lua_type(l, -1) != 0 {
                return luajit::luaL_argerror(
                    l,
                    1,
                    c"stack_size option must be a number if set".as_ptr().cast(),
                );
            }
            luajit::lua_settop(l, -2);
        }

        let Ok(code) = dump_lua_function(l, cbidx) else {
            luajit::luaL_error(l, c"Error: unable to dump given function".as_ptr().cast());
            return 0;
        };

        let top = luajit::lua_gettop(l);
        let captured = match capture_args(l, cbidx + 1, top, true) {
            Ok(c) => c,
            Err((ty, pos)) => {
                drop(code);
                return raise_arg_error(l, ty, pos);
            }
        };

        let thread = new_thread_userdata(l, 0);
        let notify_raw = libc_ext::malloc(libuv::uv_handle_size(HandleKind::Async as i32));
        if notify_raw.is_null() {
            release_parent_refs(l, &captured.parent_refs);
            return error(l, -libc::ENOMEM);
        }
        let init_rc = libuv::uv_async_init((*ctx).loop_, notify_raw, thread_exit_cb);
        if init_rc < 0 {
            libc_ext::free(notify_raw);
            release_parent_refs(l, &captured.parent_refs);
            return error(l, init_rc);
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
            release_parent_refs(l, &captured.parent_refs);
            libuv::uv_close(notify_raw, Some(thread_notify_close_cb));
            return error(l, status);
        }
        luajit::lua_pushvalue(l, -1);
        let thread_ref = luajit::luaL_ref(l, REGISTRY);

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

        1
    }
}

unsafe extern "C-unwind" fn luv_thread_self(l: *mut State) -> i32 {
    // SAFETY: Lua owns the resulting userdata and native_thread returns this thread's ID.
    unsafe { new_thread_userdata(l, native_thread::uv_thread_self()) };
    1
}

unsafe extern "C-unwind" fn luv_thread_equal(l: *mut State) -> i32 {
    // SAFETY: Both argument types are checked before native_thread reads the native IDs.
    unsafe {
        let left = &raw const (*check_thread(l, 1)).tid;
        let right = &raw const (*check_thread(l, 2)).tid;
        luajit::lua_pushboolean(
            l,
            i32::from(native_thread::uv_thread_equal(left, right) != 0),
        );
    }
    1
}

unsafe fn finish_thread(l: *mut State, detach: bool) -> i32 {
    // SAFETY: Lua checks the `ThreadHandle`; `check_live_thread` rejects a released ID
    // before it reaches `pthread_join`/`pthread_detach`.
    unsafe {
        let th = match check_live_thread(l, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        let status = if detach {
            native_thread::uv_thread_detach(&raw mut (*th).tid)
        } else {
            native_thread::uv_thread_join(&raw mut (*th).tid)
        };
        if status < 0 {
            return error(l, status);
        }
        (*th).tid = 0;
        luajit::lua_pushboolean(l, 1);
    }
    1
}

unsafe extern "C-unwind" fn luv_thread_join(l: *mut State) -> i32 {
    // SAFETY: Lua supplies the live stack with the thread to join.
    unsafe { finish_thread(l, false) }
}

unsafe extern "C-unwind" fn luv_thread_detach(l: *mut State) -> i32 {
    // SAFETY: Lua supplies the live stack with the thread to detach.
    unsafe { finish_thread(l, true) }
}

unsafe extern "C-unwind" fn luv_thread_getpriority(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with a `uv_thread` userdata at index 1.
    unsafe {
        let th = match check_live_thread(l, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        let mut prio = 0i32;
        let ret = native_thread::uv_thread_getpriority((*th).tid, &mut prio);
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_pushinteger(l, prio as isize);
        1
    }
}

unsafe extern "C-unwind" fn luv_thread_setpriority(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with a `uv_thread` userdata at index 1.
    unsafe {
        let th = match check_live_thread(l, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        let prio = luajit::luaL_checkinteger(l, 2) as i32;
        let ret = native_thread::uv_thread_setpriority((*th).tid, prio);
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_pushboolean(l, 1);
        1
    }
}

unsafe extern "C-unwind" fn luv_thread_getaffinity(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with a `uv_thread` userdata at index 1.
    unsafe {
        let th = match check_live_thread(l, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        let default_size = native_thread::uv_cpumask_size();
        if default_size < 0 {
            return error(l, default_size);
        }
        let mask_size = if luajit::lua_gettop(l) >= 2 && luajit::lua_type(l, 2) > 0 {
            luajit::luaL_checkinteger(l, 2) as i32
        } else {
            default_size
        };
        if mask_size < default_size {
            luajit::luaL_argerror(l, 2, c"cpumask size too small".as_ptr().cast());
            return 0;
        }
        let mut mask = vec![0u8; mask_size as usize];
        let ret =
            native_thread::uv_thread_getaffinity(&raw mut (*th).tid, mask.as_mut_ptr(), mask.len());
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_createtable(l, mask_size, 0);
        for (i, &b) in mask.iter().enumerate() {
            luajit::lua_pushboolean(l, i32::from(b != 0));
            luajit::lua_rawseti(l, -2, (i + 1) as i32);
        }
        1
    }
}

unsafe extern "C-unwind" fn luv_thread_setaffinity(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with `uv_thread` at 1 and mask table at 2.
    unsafe {
        let th = match check_live_thread(l, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        luajit::luaL_checktype(l, 2, 5);
        let get_old = luajit::lua_toboolean(l, 3) != 0;
        let min_size = native_thread::uv_cpumask_size();
        if min_size < 0 {
            return error(l, min_size);
        }
        let mask_size = (luajit::lua_objlen(l, 2)).max(min_size as usize);
        let mut mask = vec![0u8; mask_size];
        for (i, slot) in mask.iter_mut().enumerate() {
            luajit::lua_rawgeti(l, 2, (i + 1) as i32);
            *slot = u8::from(luajit::lua_toboolean(l, -1) != 0);
            luajit::lua_settop(l, -2);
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
        let ret = native_thread::uv_thread_setaffinity(
            &raw mut (*th).tid,
            mask.as_mut_ptr(),
            old_ptr,
            mask_size,
        );
        if ret < 0 {
            return error(l, ret);
        }
        if get_old {
            luajit::lua_createtable(l, mask_size as i32, 0);
            for (i, &b) in old_mask.iter().enumerate() {
                luajit::lua_pushboolean(l, i32::from(b != 0));
                luajit::lua_rawseti(l, -2, (i + 1) as i32);
            }
        } else {
            luajit::lua_pushboolean(l, 1);
        }
        1
    }
}

unsafe extern "C-unwind" fn luv_thread_getcpu(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ret = native_thread::uv_thread_getcpu();
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_pushinteger(l, (ret + 1) as isize);
        1
    }
}

unsafe extern "C-unwind" fn luv_thread_getname(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with a `uv_thread` userdata at index 1.
    unsafe {
        let th = match check_live_thread(l, 1) {
            Ok(th) => th,
            Err(ret) => return ret,
        };
        let mut buf = [0u8; 64];
        let ret = native_thread::uv_thread_getname(
            &raw mut (*th).tid,
            buf.as_mut_ptr().cast(),
            buf.len(),
        );
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_pushstring(l, buf.as_ptr());
        1
    }
}

unsafe extern "C-unwind" fn luv_thread_setname(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let mut len = 0usize;
        let name = luajit::luaL_checklstring(l, 1, &mut len);
        result(l, native_thread::uv_thread_setname(name.cast()))
    }
}

// Conservative opaque buffer large enough for `uv_sem_t` on macOS/Linux/Windows.
// Heap-boxed so cross-thread userdata byte copies share the exact same `uv_sem_t` pointer.
#[repr(C, align(8))]
struct SemStorage([u8; 64]);

unsafe extern "C-unwind" fn luv_new_sem(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let val = if luajit::lua_gettop(l) >= 1 && luajit::lua_type(l, 1) > 0 {
            luajit::luaL_checkinteger(l, 1)
        } else {
            0
        };
        if val < 0 {
            luajit::luaL_argerror(l, 1, c"value must be >= 0".as_ptr().cast());
            return 0;
        }
        let storage = Box::into_raw(Box::new(SemStorage([0u8; 64])));
        let ret = native_thread::uv_sem_init(storage.cast(), val as u32);
        if ret < 0 {
            let _ = Box::from_raw(storage);
            return error(l, ret);
        }
        let ud = luajit::lua_newuserdata(l, size_of::<*mut SemStorage>()).cast::<*mut SemStorage>();
        ud.write(storage);
        luajit::lua_getfield(l, REGISTRY, SEM_MT.as_ptr().cast());
        luajit::lua_setmetatable(l, -2);
        1
    }
}

unsafe extern "C-unwind" fn luv_sem_gc(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with an owning `uv_sem` userdata at index 1.
    unsafe {
        let ud = luajit::luaL_checkudata(l, 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        if !(*ud).is_null() {
            native_thread::uv_sem_destroy((*ud).cast());
            let _ = Box::from_raw(*ud);
            *ud = ptr::null_mut();
        }
        0
    }
}

unsafe extern "C-unwind" fn luv_sem_post(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with `uv_sem` userdata at index 1.
    unsafe {
        let ud = luajit::luaL_checkudata(l, 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        if !(*ud).is_null() {
            native_thread::uv_sem_post((*ud).cast());
        }
        0
    }
}

unsafe extern "C-unwind" fn luv_sem_wait(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with `uv_sem` userdata at index 1.
    unsafe {
        let ud = luajit::luaL_checkudata(l, 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        if !(*ud).is_null() {
            native_thread::uv_sem_wait((*ud).cast());
        }
        0
    }
}

unsafe extern "C-unwind" fn luv_sem_trywait(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state with `uv_sem` userdata at index 1.
    unsafe {
        let ud = luajit::luaL_checkudata(l, 1, SEM_MT.as_ptr().cast()).cast::<*mut SemStorage>();
        let ret = if (*ud).is_null() {
            -libc::EINVAL
        } else {
            native_thread::uv_sem_trywait((*ud).cast())
        };
        luajit::lua_pushboolean(l, i32::from(ret == 0));
        1
    }
}
