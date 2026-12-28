//! Pure-Rust `libuv` thread and CPU affinity/mask primitives.
//!
//! Replaces stateless `libuv` symbols (`uv_thread_*`, `uv_cpumask_size`)
//! with POSIX `pthread` implementations matching libuv 1.53 semantics on macOS and Linux.

#![allow(dead_code)]

use core::ffi::{CStr, c_int};

#[cfg(any(target_os = "macos", target_os = "linux"))]
use crate::cstr_arg::CStrArg;
use crate::ffi::libc_ext::{self, LiveThread, SchedParam, THREAD_NAME_LEN, ThreadNameBuf};

const EINVAL: i32 = 22;
const ERANGE: i32 = 34;

#[cfg(target_os = "macos")]
const ENOTSUP: i32 = 45;
#[cfg(target_os = "linux")]
const ENOTSUP: i32 = 95;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const ENOTSUP: i32 = 95;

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

#[inline]
fn neg_err(rc: c_int) -> i32 {
    if rc == 0 { 0 } else { -rc }
}

// ---------------------------------------------------------------------------
// Thread identity (`uv_thread_self`)
// ---------------------------------------------------------------------------

pub fn uv_thread_self() -> usize {
    libc_ext::pthread_self()
}

// ---------------------------------------------------------------------------
// Thread priority (`uv_thread_getpriority`, `uv_thread_setpriority`)
// ---------------------------------------------------------------------------

fn get_thread_sched_param(thread: LiveThread<'_>) -> Result<(c_int, SchedParam), i32> {
    let mut policy: c_int = 0;
    let mut param = SchedParam::zeroed();
    let rc = libc_ext::pthread_getschedparam(thread, &mut policy, &mut param);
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
    // SAFETY: Caller guarantees `tid` identifies a live thread for this call.
    let thread = unsafe { LiveThread::from_raw(tid) };
    let (_, param) = get_thread_sched_param(thread)?;
    Ok(param.sched_priority)
}

/// # Safety
/// `tid` must identify a live thread.
pub unsafe fn uv_thread_setpriority(tid: usize, priority: i32) -> Result<(), i32> {
    if !(UV_THREAD_PRIORITY_LOWEST..=UV_THREAD_PRIORITY_HIGHEST).contains(&priority) {
        return Err(-EINVAL);
    }
    // SAFETY: Caller guarantees `tid` identifies a live thread for this call.
    let thread = unsafe { LiveThread::from_raw(tid) };
    let (policy, mut param) = get_thread_sched_param(thread)?;
    let (min, max) = (
        libc_ext::sched_get_priority_min(policy),
        libc_ext::sched_get_priority_max(policy),
    );
    let Some(mapped) = map_thread_priority(priority, min, max) else {
        return Err(-EINVAL);
    };
    param.sched_priority = mapped;
    let rc = libc_ext::pthread_setschedparam(thread, policy, &param);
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

#[cfg(target_os = "linux")]
fn get_thread_affinity(thread: LiveThread<'_>, cpumask: &mut [u8]) -> Result<(), i32> {
    if cpumask.len() < LINUX_CPU_SET_BYTES * 8 {
        return Err(-EINVAL);
    }
    let mut set = libc_ext::LinuxCpuSet([0u8; LINUX_CPU_SET_BYTES]);
    let rc = libc_ext::pthread_getaffinity_np(thread, libc_ext::LINUX_CPU_SET_SIZE, &mut set);
    if rc != 0 {
        return Err(-rc);
    }
    for (i, slot) in cpumask.iter_mut().enumerate() {
        let byte = i / 8;
        let bit = i % 8;
        *slot = if byte < LINUX_CPU_SET_BYTES && (set.0[byte] & (1u8 << bit)) != 0 {
            1
        } else {
            0
        };
    }
    Ok(())
}

/// # Safety
/// `tid` must identify a live thread on Linux.
pub unsafe fn uv_thread_getaffinity(tid: usize, cpumask: &mut [u8]) -> Result<(), i32> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: Caller guarantees `tid` identifies a live thread for this call.
        let thread = unsafe { LiveThread::from_raw(tid) };
        get_thread_affinity(thread, cpumask)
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
        // SAFETY: Caller guarantees `tid` identifies a live thread for this call.
        let thread = unsafe { LiveThread::from_raw(tid) };
        if let Some(old) = oldmask {
            get_thread_affinity(thread, old)?;
        }
        let mut set = libc_ext::LinuxCpuSet([0u8; LINUX_CPU_SET_BYTES]);
        for (i, &val) in cpumask.iter().enumerate().take(LINUX_CPU_SET_BYTES * 8) {
            if val != 0 {
                set.0[i / 8] |= 1u8 << (i % 8);
            }
        }
        let rc = libc_ext::pthread_setaffinity_np(thread, libc_ext::LINUX_CPU_SET_SIZE, &set);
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
    let mut tmp = ThreadNameBuf([0u8; 64]);
    // SAFETY: Caller guarantees `tid` identifies a live thread for this call.
    let thread = unsafe { LiveThread::from_raw(tid) };
    let rc = libc_ext::pthread_getname_np(thread, &mut tmp, THREAD_NAME_LEN);
    if rc != 0 && rc != ERANGE {
        return Err(-rc);
    }
    let nul_pos = tmp
        .0
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(tmp.0.len() - 1);
    let copy_len = nul_pos.min(out.len() - 1);
    out[..copy_len].copy_from_slice(&tmp.0[..copy_len]);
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
        let cstr = CStr::from_bytes_until_nul(&buf).expect("buf is NUL-terminated");
        neg_err(libc_ext::pthread_setname_np(
            libc_ext::CurrentThread::current(),
            CStrArg::new(cstr),
        ))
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
    fn priority_mapping() {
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
        });
        handle.join().unwrap();
    }
}
