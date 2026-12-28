//! Pure-Rust `libuv` thread and CPU affinity/mask primitives.
//!
//! Replaces stateless `libuv` symbols (`uv_thread_*`, `uv_cpumask_size`)
//! with POSIX `pthread` implementations matching libuv 1.53 semantics on macOS and Linux.

#![allow(dead_code)]

use core::ffi::{CStr, c_int, c_void};
use core::ptr;

#[cfg(target_os = "macos")]
use crate::cstr_arg::CStrArg;
use crate::ffi::libc_ext::{self, PthreadAttr};

const EINVAL: i32 = 22;
const ERANGE: i32 = 34;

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
// Thread lifecycle (`uv_thread_self/create_ex/join/detach`)
// ---------------------------------------------------------------------------

struct ThreadStartPayload {
    entry: unsafe extern "C" fn(*mut c_void),
    arg: *mut c_void,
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
    libc_ext::pthread_self()
}

/// # Safety
/// `entry` and `arg` must be valid for the spawned thread.
pub unsafe fn uv_thread_create_ex(
    params: Option<&ThreadOptions>,
    entry: unsafe extern "C" fn(*mut c_void),
    arg: *mut c_void,
) -> Result<usize, i32> {
    let stack_size = params.map_or(0, requested_stack_size);
    let attr_guard = if stack_size != 0 {
        Some(PthreadAttr::with_stack_size(stack_size)?)
    } else {
        None
    };

    let payload = Box::into_raw(Box::new(ThreadStartPayload { entry, arg }));
    let attr_ptr = attr_guard.as_ref().map_or(ptr::null(), PthreadAttr::as_ptr);
    let mut tid = 0usize;
    // SAFETY: `tid`, `attr_ptr`, `thread_trampoline`, and `payload` are valid for `pthread_create`;
    // if creation fails, reclaim `payload` immediately.
    let rc = unsafe {
        let rc =
            libc_ext::pthread_create(&raw mut tid, attr_ptr, thread_trampoline, payload.cast());
        if rc != 0 {
            drop(Box::from_raw(payload));
        }
        rc
    };
    if rc == 0 { Ok(tid) } else { Err(-rc) }
}

/// # Safety
/// `tid` must be a joinable `pthread_t`.
pub unsafe fn uv_thread_join(tid: usize) -> i32 {
    // SAFETY: Caller supplies a valid joinable `pthread_t`.
    neg_err(unsafe { libc_ext::pthread_join(tid, ptr::null_mut()) })
}

/// # Safety
/// `tid` must be a detachable `pthread_t`.
pub unsafe fn uv_thread_detach(tid: usize) -> i32 {
    // SAFETY: Caller supplies a valid detachable `pthread_t`.
    neg_err(unsafe { libc_ext::pthread_detach(tid) })
}

// ---------------------------------------------------------------------------
// Thread priority (`uv_thread_getpriority`, `uv_thread_setpriority`)
// ---------------------------------------------------------------------------

/// # Safety
/// `tid` must identify a live thread.
unsafe fn get_thread_sched_param(tid: usize) -> Result<(c_int, SchedParam), i32> {
    let mut policy: c_int = 0;
    let mut param = SchedParam {
        sched_priority: 0,
        _opaque: [0; 4],
    };
    // SAFETY: `tid` is live and `policy`/`param` are valid writable buffers.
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
/// `tid` must identify a live thread.
pub unsafe fn uv_thread_getpriority(tid: usize) -> Result<i32, i32> {
    // SAFETY: Caller guarantees `tid` identifies a live thread.
    let (_, param) = unsafe { get_thread_sched_param(tid) }?;
    Ok(param.sched_priority)
}

/// # Safety
/// `tid` must identify a live thread.
pub unsafe fn uv_thread_setpriority(tid: usize, priority: i32) -> Result<(), i32> {
    if !(UV_THREAD_PRIORITY_LOWEST..=UV_THREAD_PRIORITY_HIGHEST).contains(&priority) {
        return Err(-EINVAL);
    }
    // SAFETY: Caller guarantees `tid` identifies a live thread.
    let (policy, mut param) = unsafe { get_thread_sched_param(tid) }?;
    let (min, max) = (
        libc_ext::sched_get_priority_min(policy),
        libc_ext::sched_get_priority_max(policy),
    );
    let Some(mapped) = map_thread_priority(priority, min, max) else {
        return Err(-EINVAL);
    };
    param.sched_priority = mapped;
    // SAFETY: `param` has a valid priority within `[min, max]` for `policy`.
    let rc = unsafe { libc_ext::pthread_setschedparam(tid, policy, (&raw const param).cast()) };
    if rc == 0 { Ok(()) } else { Err(-rc) }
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
        let cpu = libc_ext::sched_getcpu();
        if cpu < 0 { -EINVAL } else { cpu }
    }
    #[cfg(not(target_os = "linux"))]
    {
        -ENOTSUP
    }
}

/// # Safety
/// `tid` must identify a live thread on Linux.
pub unsafe fn uv_thread_getaffinity(tid: usize, cpumask: &mut [u8]) -> Result<(), i32> {
    #[cfg(target_os = "linux")]
    {
        if cpumask.len() < LINUX_CPU_SET_BYTES * 8 {
            return Err(-EINVAL);
        }
        let mut set = [0u8; LINUX_CPU_SET_BYTES];
        // SAFETY: `tid` is a live thread and `set` is 128 bytes (`cpu_set_t`).
        let rc = unsafe {
            libc_ext::pthread_getaffinity_np(tid, LINUX_CPU_SET_BYTES, set.as_mut_ptr().cast())
        };
        if rc != 0 {
            return Err(-rc);
        }
        for (i, slot) in cpumask.iter_mut().enumerate() {
            let byte = i / 8;
            let bit = i % 8;
            *slot = if byte < LINUX_CPU_SET_BYTES && (set[byte] & (1u8 << bit)) != 0 {
                1
            } else {
                0
            };
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (tid, cpumask);
        Err(-ENOTSUP)
    }
}

/// # Safety
/// `tid` must identify a live thread on Linux.
pub unsafe fn uv_thread_setaffinity(
    tid: usize,
    cpumask: &[u8],
    oldmask: Option<&mut [u8]>,
) -> Result<(), i32> {
    #[cfg(target_os = "linux")]
    {
        if cpumask.len() < LINUX_CPU_SET_BYTES * 8 {
            return Err(-EINVAL);
        }
        if let Some(old) = oldmask {
            // SAFETY: Caller guarantees `tid` identifies a live thread.
            unsafe { uv_thread_getaffinity(tid, old) }?;
        }
        let mut set = [0u8; LINUX_CPU_SET_BYTES];
        for (i, &val) in cpumask.iter().enumerate().take(LINUX_CPU_SET_BYTES * 8) {
            if val != 0 {
                set[i / 8] |= 1u8 << (i % 8);
            }
        }
        // SAFETY: `tid` is a live thread and `set` is a valid 128-byte `cpu_set_t`.
        let rc = unsafe {
            libc_ext::pthread_setaffinity_np(tid, LINUX_CPU_SET_BYTES, set.as_ptr().cast())
        };
        if rc == 0 { Ok(()) } else { Err(-rc) }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (tid, cpumask, oldmask);
        Err(-ENOTSUP)
    }
}

// ---------------------------------------------------------------------------
// Thread name (`uv_thread_getname`, `uv_thread_setname`)
// ---------------------------------------------------------------------------

/// # Safety
/// `tid` must identify a live thread.
pub unsafe fn uv_thread_getname(tid: usize, out: &mut [u8]) -> Result<usize, i32> {
    if out.is_empty() {
        return Err(-EINVAL);
    }
    let mut tmp = [0u8; 64];
    // SAFETY: `tid` is a live thread ID and `tmp` is a 64-byte writable buffer.
    let rc = unsafe { libc_ext::pthread_getname_np(tid, tmp.as_mut_ptr().cast(), tmp.len()) };
    if rc != 0 && rc != ERANGE {
        return Err(-rc);
    }
    let nul_pos = tmp.iter().position(|&b| b == 0).unwrap_or(tmp.len() - 1);
    let copy_len = nul_pos.min(out.len() - 1);
    out[..copy_len].copy_from_slice(&tmp[..copy_len]);
    out[copy_len] = 0;
    Ok(copy_len)
}

/// Names the calling thread; the system cuts a name that is too long for it.
pub fn uv_thread_setname(name: &CStr) -> i32 {
    let bytes = name.to_bytes();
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
        let cstr = CStr::from_bytes_until_nul(&buf).expect("buf is NUL-terminated");
        neg_err(libc_ext::pthread_setname_np(CStrArg::new(cstr)))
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

    #[test]
    fn priority_and_stack_size_mapping() {
        assert_eq!(
            requested_stack_size(&ThreadOptions {
                flags: 0,
                stack_size: 1024,
            }),
            0
        );
        assert_eq!(
            requested_stack_size(&ThreadOptions {
                flags: UV_THREAD_HAS_STACK_SIZE,
                stack_size: 1024,
            }),
            65536
        );
        assert_eq!(
            requested_stack_size(&ThreadOptions {
                flags: UV_THREAD_HAS_STACK_SIZE,
                stack_size: 65537,
            }),
            81920
        );
        assert_eq!(
            map_thread_priority(UV_THREAD_PRIORITY_LOWEST, 0, 100),
            Some(0)
        );
        assert_eq!(
            map_thread_priority(UV_THREAD_PRIORITY_NORMAL, 0, 100),
            Some(50)
        );
        assert_eq!(
            map_thread_priority(UV_THREAD_PRIORITY_HIGHEST, 0, 100),
            Some(100)
        );
        assert_eq!(map_thread_priority(99, 0, 100), None);
        assert_eq!(
            map_thread_priority(UV_THREAD_PRIORITY_NORMAL, -1, 100),
            None
        );
    }

    #[test]
    fn thread_self_and_setname_are_safe() {
        let handle = std::thread::spawn(|| {
            assert_ne!(uv_thread_self(), 0);
            assert_eq!(uv_thread_setname(c"rvi-test-th"), 0);
            assert!(PthreadAttr::with_stack_size(256 * 1024).is_ok());
        });
        handle.join().unwrap();
    }
}
