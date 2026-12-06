//! Pure-Rust `libuv` thread, mutex, semaphore, and CPU affinity/mask primitives.
//!
//! Replaces 21 stateless `libuv` symbols (`uv_mutex_*`, `uv_sem_*`, `uv_thread_*`,
//! `uv_cpumask_size`) with POSIX `pthread` / Rust `std::sync` implementations matching
//! libuv 1.53 semantics on macOS and Linux.

#![allow(dead_code)]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use std::sync::{Condvar, Mutex};

use crate::ffi::libc_ext;

const EINVAL: i32 = 22;
const ENOMEM: i32 = 12;
const ERANGE: i32 = 34;

#[cfg(target_os = "macos")]
const EAGAIN: i32 = 35;
#[cfg(target_os = "linux")]
const EAGAIN: i32 = 11;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const EAGAIN: i32 = 11;

#[cfg(target_os = "macos")]
const ENOTSUP: i32 = 45;
#[cfg(target_os = "linux")]
const ENOTSUP: i32 = 95;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const ENOTSUP: i32 = 95;

// libuv `uv_thread_create_flags`
const UV_THREAD_HAS_STACK_SIZE: u32 = 1;

// libuv `UV_THREAD_PRIORITY_*` levels (matched by `lua/luv/constants.rs`)
const UV_THREAD_PRIORITY_HIGHEST: i32 = 2;
const UV_THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
const UV_THREAD_PRIORITY_NORMAL: i32 = 0;
const UV_THREAD_PRIORITY_BELOW_NORMAL: i32 = -1;
const UV_THREAD_PRIORITY_LOWEST: i32 = -2;

#[repr(C)]
pub struct ThreadOptions {
    pub flags: u32,
    pub stack_size: usize,
}

#[repr(C, align(8))]
struct PthreadAttr([u8; 64]);

#[repr(C)]
struct SchedParam {
    sched_priority: c_int,
    _opaque: [u8; 4],
}

#[inline]
fn neg_err(rc: c_int) -> i32 {
    if rc == 0 { 0 } else { -rc }
}

// ---------------------------------------------------------------------------
// Mutex (`uv_mutex_init`, `uv_mutex_destroy`, `uv_mutex_lock`, `uv_mutex_unlock`)
// ---------------------------------------------------------------------------

/// # Safety
/// `mutex` must point to writable storage aligned and sized for `pthread_mutex_t`
/// (64 bytes on macOS, 40 bytes on Linux).
pub unsafe fn uv_mutex_init(mutex: *mut c_void) -> i32 {
    if mutex.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies uninitialized storage sized for `pthread_mutex_t`.
    neg_err(unsafe { libc_ext::pthread_mutex_init(mutex, ptr::null()) })
}

/// # Safety
/// `mutex` must be initialized by `uv_mutex_init` and unlocked with no active waiters.
pub unsafe fn uv_mutex_destroy(mutex: *mut c_void) {
    if mutex.is_null() {
        return;
    }
    // SAFETY: Caller owns the unlocked mutex.
    let rc = unsafe { libc_ext::pthread_mutex_destroy(mutex) };
    if rc != 0 {
        std::process::abort();
    }
}

/// # Safety
/// `mutex` must be initialized by `uv_mutex_init`.
pub unsafe fn uv_mutex_lock(mutex: *mut c_void) {
    // SAFETY: Caller supplies an initialized mutex.
    let rc = unsafe { libc_ext::pthread_mutex_lock(mutex) };
    if rc != 0 {
        std::process::abort();
    }
}

/// # Safety
/// `mutex` must be initialized and currently locked by the calling thread.
pub unsafe fn uv_mutex_unlock(mutex: *mut c_void) {
    // SAFETY: Caller holds the mutex.
    let rc = unsafe { libc_ext::pthread_mutex_unlock(mutex) };
    if rc != 0 {
        std::process::abort();
    }
}

// ---------------------------------------------------------------------------
// Semaphore (`uv_sem_init`, `uv_sem_destroy`, `uv_sem_post`, `uv_sem_wait`, `uv_sem_trywait`)
// ---------------------------------------------------------------------------

struct NativeSem {
    count: Mutex<u32>,
    cvar: Condvar,
}

impl NativeSem {
    fn post(&self) {
        let mut guard = self
            .count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = guard.saturating_add(1);
        self.cvar.notify_one();
    }

    fn wait(&self) {
        let mut guard = self
            .count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while *guard == 0 {
            guard = self
                .cvar
                .wait(guard)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        *guard -= 1;
    }

    fn try_wait(&self) -> i32 {
        let mut guard = self
            .count
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *guard > 0 {
            *guard -= 1;
            0
        } else {
            -EAGAIN
        }
    }
}

/// # Safety
/// `sem` must point to writable storage at least `size_of::<*mut c_void>()` bytes, aligned to pointer width.
pub unsafe fn uv_sem_init(sem: *mut c_void, value: u32) -> i32 {
    if sem.is_null() {
        return -EINVAL;
    }
    let boxed = Box::into_raw(Box::new(NativeSem {
        count: Mutex::new(value),
        cvar: Condvar::new(),
    }));
    // SAFETY: Caller provides aligned writable semaphore storage.
    unsafe { sem.cast::<*mut NativeSem>().write(boxed) };
    0
}

/// # Safety
/// `sem` must have been initialized by `uv_sem_init` and have no concurrent waiters.
pub unsafe fn uv_sem_destroy(sem: *mut c_void) {
    if sem.is_null() {
        return;
    }
    // SAFETY: Caller owns the initialized semaphore slot.
    unsafe {
        let slot = sem.cast::<*mut NativeSem>();
        let ptr = *slot;
        if !ptr.is_null() {
            *slot = ptr::null_mut();
            drop(Box::from_raw(ptr));
        }
    }
}

/// # Safety
/// `sem` must be initialized by `uv_sem_init`.
pub unsafe fn uv_sem_post(sem: *mut c_void) {
    if sem.is_null() {
        return;
    }
    // SAFETY: Caller provides a live initialized semaphore.
    let inner = unsafe { &**sem.cast::<*mut NativeSem>() };
    inner.post();
}

/// # Safety
/// `sem` must be initialized by `uv_sem_init`.
pub unsafe fn uv_sem_wait(sem: *mut c_void) {
    if sem.is_null() {
        return;
    }
    // SAFETY: Caller provides a live initialized semaphore.
    let inner = unsafe { &**sem.cast::<*mut NativeSem>() };
    inner.wait();
}

/// # Safety
/// `sem` must be initialized by `uv_sem_init`.
pub unsafe fn uv_sem_trywait(sem: *mut c_void) -> i32 {
    if sem.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller provides a live initialized semaphore slot; `as_ref` guards null.
    let Some(inner) = (unsafe { (*sem.cast::<*mut NativeSem>()).as_ref() }) else {
        return -EINVAL;
    };
    inner.try_wait()
}

// ---------------------------------------------------------------------------
// Thread lifecycle (`uv_thread_self/equal/create/create_ex/join/detach`)
// ---------------------------------------------------------------------------

struct ThreadStartPayload {
    entry: unsafe extern "C" fn(*mut c_void),
    arg: *mut c_void,
}

struct ScopedPthreadAttr(PthreadAttr);

impl ScopedPthreadAttr {
    fn with_stack_size(stack_size: usize) -> Result<Self, i32> {
        let mut attr = PthreadAttr([0u8; 64]);
        // SAFETY: `attr` is 8-byte aligned and 64 bytes wide (>= sizeof(pthread_attr_t)).
        let init_rc = unsafe { libc_ext::pthread_attr_init((&raw mut attr).cast()) };
        if init_rc != 0 {
            return Err(-init_rc);
        }
        let mut guard = Self(attr);
        // SAFETY: `guard.0` was initialized above; `Drop` destroys it on error.
        let set_rc =
            unsafe { libc_ext::pthread_attr_setstacksize((&raw mut guard.0).cast(), stack_size) };
        if set_rc != 0 {
            return Err(-set_rc);
        }
        Ok(guard)
    }

    fn as_ptr(&self) -> *const c_void {
        (&raw const self.0).cast()
    }
}

impl Drop for ScopedPthreadAttr {
    fn drop(&mut self) {
        // SAFETY: `self.0` was initialized in `ScopedPthreadAttr::with_stack_size`.
        unsafe {
            let _ = libc_ext::pthread_attr_destroy((&raw mut self.0).cast());
        }
    }
}

fn requested_stack_size(opts: &ThreadOptions) -> usize {
    if (opts.flags & UV_THREAD_HAS_STACK_SIZE) == 0 || opts.stack_size == 0 {
        return 0;
    }
    const PAGE_SIZE: usize = 16384;
    const MIN_STACK: usize = 65536;
    let rounded = opts.stack_size.saturating_add(PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    rounded.max(MIN_STACK)
}

unsafe extern "C" fn thread_trampoline(raw: *mut c_void) -> *mut c_void {
    // SAFETY: `raw` was allocated via `Box::into_raw` in `uv_thread_create_ex` with a valid
    // caller-supplied entry function and argument pointer.
    unsafe {
        let payload = Box::from_raw(raw.cast::<ThreadStartPayload>());
        (payload.entry)(payload.arg);
    }
    ptr::null_mut()
}

pub fn uv_thread_self() -> usize {
    // SAFETY: `pthread_self` has no preconditions.
    unsafe { libc_ext::pthread_self() }
}

/// # Safety
/// `left` and `right` must be valid pointers to `usize` thread IDs.
pub unsafe fn uv_thread_equal(left: *const usize, right: *const usize) -> i32 {
    if left.is_null() || right.is_null() {
        return 0;
    }
    // SAFETY: Caller provides valid pointers to `pthread_t`-sized IDs.
    unsafe { libc_ext::pthread_equal(*left, *right) }
}

/// # Safety
/// `tid` must be writable; `entry` and `arg` must be valid for the spawned thread.
pub unsafe fn uv_thread_create_ex(
    tid: *mut usize,
    params: *const c_void,
    entry: unsafe extern "C" fn(*mut c_void),
    arg: *mut c_void,
) -> i32 {
    if tid.is_null() {
        return -EINVAL;
    }

    let stack_size = if params.is_null() {
        0
    } else {
        // SAFETY: Caller passes a valid `ThreadOptions` pointer when non-null.
        requested_stack_size(unsafe { &*params.cast::<ThreadOptions>() })
    };

    let attr_guard = if stack_size != 0 {
        match ScopedPthreadAttr::with_stack_size(stack_size) {
            Ok(g) => Some(g),
            Err(e) => return e,
        }
    } else {
        None
    };

    let payload = Box::into_raw(Box::new(ThreadStartPayload { entry, arg }));
    let attr_ptr = attr_guard
        .as_ref()
        .map_or(ptr::null(), ScopedPthreadAttr::as_ptr);
    // SAFETY: `tid`, `attr_ptr`, `thread_trampoline`, and `payload` are valid for `pthread_create`;
    // if creation fails, reclaim `payload` immediately.
    let rc = unsafe {
        let rc = libc_ext::pthread_create(tid, attr_ptr, thread_trampoline, payload.cast());
        if rc != 0 {
            drop(Box::from_raw(payload));
        }
        rc
    };
    neg_err(rc)
}

/// # Safety
/// `tid` must be writable; `entry` and `arg` must be valid for the spawned thread.
pub unsafe fn uv_thread_create(
    tid: *mut usize,
    entry: unsafe extern "C" fn(*mut c_void),
    arg: *mut c_void,
) -> i32 {
    // SAFETY: Delegates to `uv_thread_create_ex` with default options.
    unsafe { uv_thread_create_ex(tid, ptr::null(), entry, arg) }
}

/// # Safety
/// `tid` must point to a joinable thread ID.
pub unsafe fn uv_thread_join(tid: *mut usize) -> i32 {
    if tid.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies a valid joinable `pthread_t`.
    neg_err(unsafe { libc_ext::pthread_join(*tid, ptr::null_mut()) })
}

/// # Safety
/// `tid` must point to a joinable thread ID.
pub unsafe fn uv_thread_detach(tid: *mut usize) -> i32 {
    if tid.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies a valid detachable `pthread_t`.
    neg_err(unsafe { libc_ext::pthread_detach(*tid) })
}

// ---------------------------------------------------------------------------
// Thread priority (`uv_thread_getpriority`, `uv_thread_setpriority`)
// ---------------------------------------------------------------------------

fn get_thread_sched_param(tid: usize) -> Result<(c_int, SchedParam), i32> {
    let mut policy: c_int = 0;
    let mut param = SchedParam {
        sched_priority: 0,
        _opaque: [0; 4],
    };
    // SAFETY: `policy` and `param` are valid writable buffers.
    let rc =
        unsafe { libc_ext::pthread_getschedparam(tid, &raw mut policy, (&raw mut param).cast()) };
    if rc != 0 {
        Err(-rc)
    } else {
        Ok((policy, param))
    }
}

fn map_thread_priority(priority: i32, min: c_int, max: c_int) -> Option<c_int> {
    if min < 0 || max < 0 {
        return None;
    }
    let normal = (min + max) / 2;
    match priority {
        UV_THREAD_PRIORITY_LOWEST => Some(min),
        UV_THREAD_PRIORITY_BELOW_NORMAL => Some((min + normal) / 2),
        UV_THREAD_PRIORITY_NORMAL => Some(normal),
        UV_THREAD_PRIORITY_ABOVE_NORMAL => Some((normal + max) / 2),
        UV_THREAD_PRIORITY_HIGHEST => Some(max),
        _ => None,
    }
}

/// # Safety
/// `priority` must be a valid writable pointer.
pub unsafe fn uv_thread_getpriority(tid: usize, priority: *mut i32) -> i32 {
    if priority.is_null() {
        return -EINVAL;
    }
    let (_, param) = match get_thread_sched_param(tid) {
        Ok(v) => v,
        Err(e) => return e,
    };
    // SAFETY: Checked non-null above.
    unsafe { *priority = param.sched_priority };
    0
}

/// # Safety
/// `tid` must identify a live thread.
pub unsafe fn uv_thread_setpriority(tid: usize, priority: i32) -> i32 {
    if !(UV_THREAD_PRIORITY_LOWEST..=UV_THREAD_PRIORITY_HIGHEST).contains(&priority) {
        return -EINVAL;
    }
    let (policy, mut param) = match get_thread_sched_param(tid) {
        Ok(v) => v,
        Err(e) => return e,
    };
    // SAFETY: `policy` was returned by `pthread_getschedparam`.
    let (min, max) = unsafe {
        (
            libc_ext::sched_get_priority_min(policy),
            libc_ext::sched_get_priority_max(policy),
        )
    };
    let Some(mapped) = map_thread_priority(priority, min, max) else {
        return -EINVAL;
    };
    param.sched_priority = mapped;
    // SAFETY: `param` has a valid priority within `[min, max]` for `policy`.
    neg_err(unsafe { libc_ext::pthread_setschedparam(tid, policy, (&raw const param).cast()) })
}

// ---------------------------------------------------------------------------
// Thread affinity & CPU (`uv_cpumask_size`, `uv_thread_get/setaffinity`, `uv_thread_getcpu`)
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
const LINUX_CPU_SET_BYTES: usize = 128; // CPU_SETSIZE = 1024 bits

pub fn uv_cpumask_size() -> i32 {
    #[cfg(target_os = "linux")]
    {
        (LINUX_CPU_SET_BYTES * 8) as i32
    }
    #[cfg(not(target_os = "linux"))]
    {
        -ENOTSUP
    }
}

pub fn uv_thread_getcpu() -> i32 {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `sched_getcpu` has no preconditions.
        let cpu = unsafe { libc_ext::sched_getcpu() };
        if cpu < 0 { -EINVAL } else { cpu }
    }
    #[cfg(not(target_os = "linux"))]
    {
        -ENOTSUP
    }
}

/// # Safety
/// `tid` and `cpumask` (of length `mask_size`) must be valid pointers on Linux.
pub unsafe fn uv_thread_getaffinity(tid: *mut usize, cpumask: *mut u8, mask_size: usize) -> i32 {
    #[cfg(target_os = "linux")]
    {
        if tid.is_null() || cpumask.is_null() || mask_size < LINUX_CPU_SET_BYTES * 8 {
            return -EINVAL;
        }
        let mut set = [0u8; LINUX_CPU_SET_BYTES];
        // SAFETY: `tid` is non-null and `set` is 128 bytes (`cpu_set_t`).
        let rc = unsafe {
            libc_ext::pthread_getaffinity_np(*tid, LINUX_CPU_SET_BYTES, set.as_mut_ptr().cast())
        };
        if rc != 0 {
            return -rc;
        }
        // SAFETY: Caller guarantees `cpumask` is writable for `mask_size` bytes.
        let out = unsafe { core::slice::from_raw_parts_mut(cpumask, mask_size) };
        for (i, slot) in out.iter_mut().enumerate() {
            let byte = i / 8;
            let bit = i % 8;
            *slot = if byte < LINUX_CPU_SET_BYTES && (set[byte] & (1u8 << bit)) != 0 {
                1
            } else {
                0
            };
        }
        0
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (tid, cpumask, mask_size);
        -ENOTSUP
    }
}

/// # Safety
/// `tid`, `cpumask`, and optional `oldmask` (of length `mask_size`) must be valid pointers on Linux.
pub unsafe fn uv_thread_setaffinity(
    tid: *mut usize,
    cpumask: *mut u8,
    oldmask: *mut u8,
    mask_size: usize,
) -> i32 {
    #[cfg(target_os = "linux")]
    {
        if tid.is_null() || cpumask.is_null() || mask_size < LINUX_CPU_SET_BYTES * 8 {
            return -EINVAL;
        }
        if !oldmask.is_null() {
            // SAFETY: Validated `tid` and `oldmask` length.
            let rc = unsafe { uv_thread_getaffinity(tid, oldmask, mask_size) };
            if rc != 0 {
                return rc;
            }
        }
        let mut set = [0u8; LINUX_CPU_SET_BYTES];
        // SAFETY: Caller guarantees `cpumask` is readable for `mask_size` bytes.
        let input = unsafe { core::slice::from_raw_parts(cpumask, mask_size) };
        for (i, &val) in input.iter().enumerate().take(LINUX_CPU_SET_BYTES * 8) {
            if val != 0 {
                set[i / 8] |= 1u8 << (i % 8);
            }
        }
        // SAFETY: `tid` is non-null and `set` is a valid 128-byte `cpu_set_t`.
        neg_err(unsafe {
            libc_ext::pthread_setaffinity_np(*tid, LINUX_CPU_SET_BYTES, set.as_ptr().cast())
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (tid, cpumask, oldmask, mask_size);
        -ENOTSUP
    }
}

// ---------------------------------------------------------------------------
// Thread name (`uv_thread_getname`, `uv_thread_setname`)
// ---------------------------------------------------------------------------

/// # Safety
/// `tid` must point to a live thread ID; `name` must be writable for `size` bytes.
pub unsafe fn uv_thread_getname(tid: *mut usize, name: *mut c_char, size: usize) -> i32 {
    if tid.is_null() || name.is_null() || size == 0 {
        return -EINVAL;
    }
    let mut tmp = [0u8; 64];
    // SAFETY: `tid` is non-null and `tmp` is a 64-byte writable buffer.
    let rc = unsafe { libc_ext::pthread_getname_np(*tid, tmp.as_mut_ptr().cast(), tmp.len()) };
    if rc != 0 && rc != ERANGE {
        return -rc;
    }
    let nul_pos = tmp.iter().position(|&b| b == 0).unwrap_or(tmp.len() - 1);
    let copy_len = nul_pos.min(size - 1);
    // SAFETY: `name` is writable for `size` bytes (`copy_len + 1 <= size`).
    let dst = unsafe { core::slice::from_raw_parts_mut(name.cast::<u8>(), size) };
    dst[..copy_len].copy_from_slice(&tmp[..copy_len]);
    dst[copy_len] = 0;
    0
}

/// # Safety
/// `name` must be a valid NUL-terminated C string.
pub unsafe fn uv_thread_setname(name: *const c_char) -> i32 {
    if name.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies a valid NUL-terminated C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(name) }.to_bytes();
    #[cfg(target_os = "macos")]
    const MAX_NAME: usize = 63;
    #[cfg(not(target_os = "macos"))]
    const MAX_NAME: usize = 15;

    let mut buf = [0u8; 64];
    let copy_len = bytes.len().min(MAX_NAME);
    buf[..copy_len].copy_from_slice(&bytes[..copy_len]);
    buf[copy_len] = 0;

    #[cfg(target_os = "macos")]
    {
        // SAFETY: `buf` is a NUL-terminated C string <= 64 bytes.
        neg_err(unsafe { libc_ext::pthread_setname_np(buf.as_ptr().cast()) })
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `pthread_self()` is valid and `buf` is <= 16 bytes NUL-terminated.
        neg_err(unsafe {
            libc_ext::pthread_setname_np(libc_ext::pthread_self(), buf.as_ptr().cast())
        })
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = buf;
        -ENOTSUP
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    #[test]
    fn mutex_lock_unlock_roundtrip() {
        let mut storage = [0u64; 12];
        // SAFETY: 96-byte 8-byte-aligned buffer satisfies `pthread_mutex_t` on macOS/Linux.
        unsafe {
            assert_eq!(uv_mutex_init(storage.as_mut_ptr().cast()), 0);
            uv_mutex_lock(storage.as_mut_ptr().cast());
            uv_mutex_unlock(storage.as_mut_ptr().cast());
            uv_mutex_destroy(storage.as_mut_ptr().cast());
        }
    }

    #[test]
    fn semaphore_post_wait_trywait_roundtrip() {
        let mut storage = [0u64; 8];
        // SAFETY: 64-byte aligned storage for `NativeSem` pointer.
        unsafe {
            assert_eq!(uv_sem_init(storage.as_mut_ptr().cast(), 1), 0);
            assert_eq!(uv_sem_trywait(storage.as_mut_ptr().cast()), 0);
            assert_eq!(uv_sem_trywait(storage.as_mut_ptr().cast()), -EAGAIN);
            uv_sem_post(storage.as_mut_ptr().cast());
            uv_sem_wait(storage.as_mut_ptr().cast());
            assert_eq!(uv_sem_trywait(storage.as_mut_ptr().cast()), -EAGAIN);
            uv_sem_destroy(storage.as_mut_ptr().cast());
        }
    }

    #[test]
    fn thread_create_join_name_and_priority() {
        static RAN: AtomicI32 = AtomicI32::new(0);
        unsafe extern "C" fn worker(arg: *mut c_void) {
            // SAFETY: `arg` points to `RAN` and name is a valid C literal.
            unsafe {
                let _ = uv_thread_setname(c"rvi-test-th".as_ptr());
                let mut self_tid = uv_thread_self();
                let mut buf = [0 as c_char; 32];
                assert_eq!(
                    uv_thread_getname(&raw mut self_tid, buf.as_mut_ptr(), buf.len()),
                    0
                );
                let got = core::ffi::CStr::from_ptr(buf.as_ptr()).to_str().unwrap();
                assert_eq!(got, "rvi-test-th");
                let mut prio = 0i32;
                assert_eq!(uv_thread_getpriority(self_tid, &raw mut prio), 0);
                let flag = &*arg.cast::<AtomicI32>();
                flag.store(42, Ordering::SeqCst);
            }
        }

        let mut tid = 0usize;
        let opts = ThreadOptions {
            flags: UV_THREAD_HAS_STACK_SIZE,
            stack_size: 256 * 1024,
        };
        // SAFETY: Valid `tid`, `opts`, `worker`, and static `RAN`.
        unsafe {
            assert_eq!(
                uv_thread_create_ex(
                    &raw mut tid,
                    (&raw const opts).cast(),
                    worker,
                    (&raw const RAN).cast_mut().cast(),
                ),
                0
            );
            assert_eq!(uv_thread_equal(&raw const tid, &raw const tid), 1);
            assert_eq!(uv_thread_join(&raw mut tid), 0);
        }
        assert_eq!(RAN.load(Ordering::SeqCst), 42);
    }
}
