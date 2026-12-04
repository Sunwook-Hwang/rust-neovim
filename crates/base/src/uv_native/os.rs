//! Pure Rust stateless OS, time, memory, environment, and system-query primitives
//! replacing `libuv` OS functions.

use core::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::ffi::libc_ext;

const EINVAL: i32 = 22;
const ENOENT: i32 = 2;
const ENOMEM: i32 = 12;
const ERANGE: i32 = 34;
const ENOSYS: i32 = if cfg!(target_os = "macos") { 78 } else { 38 };
const ENOBUFS: i32 = if cfg!(target_os = "macos") { 55 } else { 105 };
const ENXIO: i32 = 6;

const UV_VERSION_HEX: u32 = 0x01_34_01; // 1.52.1, pinned by Neovim 0.12.6 (cmake.deps/deps.txt)
const UV_VERSION_STR: &CStr = c"1.52.1";

fn raw_errno() -> i32 {
    // SAFETY: Platform errno pointer is always valid for the current thread.
    unsafe {
        #[cfg(target_os = "macos")]
        let e = *libc_ext::__error();
        #[cfg(target_os = "linux")]
        let e = *libc_ext::__errno_location();
        e
    }
}

fn last_errno() -> i32 {
    let e = raw_errno();
    if e > 0 { -e } else { -EINVAL }
}

fn clear_errno() {
    // SAFETY: Platform errno pointer is always valid for the current thread.
    unsafe {
        #[cfg(target_os = "macos")]
        {
            *libc_ext::__error() = 0;
        }
        #[cfg(target_os = "linux")]
        {
            *libc_ext::__errno_location() = 0;
        }
    }
}

/// Copy `src` into `buf` with libuv's exact `EINVAL`/`ENOBUFS` contract:
/// when `buf`/`size` is null or `*size == 0`, returns `-EINVAL` without modifying `*size`;
/// on insufficient non-zero capacity, sets `*size = src.len() + 1` and returns `-ENOBUFS`;
/// on success writes NUL-terminated bytes, sets `*size = src.len()`, and returns `0`.
unsafe fn copy_str_enobufs(src: &[u8], buf: *mut u8, size: *mut usize) -> i32 {
    if buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `size` is valid and `buf` is writable for `*size` bytes.
    unsafe {
        let cap = *size;
        if cap == 0 {
            return -EINVAL;
        }
        if src.len() + 1 > cap {
            *size = src.len() + 1;
            return -ENOBUFS;
        }
        ptr::copy_nonoverlapping(src.as_ptr(), buf, src.len());
        *buf.add(src.len()) = 0;
        *size = src.len();
        0
    }
}

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: c_long,
}

#[repr(C)]
struct Timeval {
    tv_sec: i64,
    #[cfg(target_os = "macos")]
    tv_usec: c_int,
    #[cfg(target_os = "linux")]
    tv_usec: c_long,
}

#[repr(C)]
struct UvTimeval64 {
    tv_sec: i64,
    tv_usec: i32,
}

#[repr(C)]
struct UvTimespec64 {
    tv_sec: i64,
    tv_nsec: i32,
}

#[repr(C)]
struct SysRusage {
    ru_utime: Timeval,
    ru_stime: Timeval,
    ru_maxrss: c_long,
    ru_ixrss: c_long,
    ru_idrss: c_long,
    ru_isrss: c_long,
    ru_minflt: c_long,
    ru_majflt: c_long,
    ru_nswap: c_long,
    ru_inblock: c_long,
    ru_oublock: c_long,
    ru_msgsnd: c_long,
    ru_msgrcv: c_long,
    ru_nsignals: c_long,
    ru_nvcsw: c_long,
    ru_nivcsw: c_long,
}

#[repr(C)]
struct UvTimeval {
    tv_sec: c_long,
    tv_usec: c_long,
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

#[cfg(target_os = "macos")]
#[repr(C)]
struct Utsname {
    sysname: [u8; 256],
    nodename: [u8; 256],
    release: [u8; 256],
    version: [u8; 256],
    machine: [u8; 256],
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct Utsname {
    sysname: [u8; 65],
    nodename: [u8; 65],
    release: [u8; 65],
    version: [u8; 65],
    machine: [u8; 65],
    domainname: [u8; 65],
}

#[cfg(target_os = "macos")]
#[repr(C)]
struct Passwd {
    pw_name: *mut c_char,
    pw_passwd: *mut c_char,
    pw_uid: u32,
    pw_gid: u32,
    pw_change: i64,
    pw_class: *mut c_char,
    pw_gecos: *mut c_char,
    pw_dir: *mut c_char,
    pw_shell: *mut c_char,
    pw_expire: i64,
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct Passwd {
    pw_name: *mut c_char,
    pw_passwd: *mut c_char,
    pw_uid: u32,
    pw_gid: u32,
    pw_gecos: *mut c_char,
    pw_dir: *mut c_char,
    pw_shell: *mut c_char,
}

#[repr(C)]
struct UvPasswd {
    username: *mut c_char,
    uid: c_ulong,
    gid: c_ulong,
    shell: *mut c_char,
    homedir: *mut c_char,
}

#[repr(C)]
struct UvEnvItem {
    name: *mut c_char,
    value: *mut c_char,
}

#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::{
    _NSGetExecutablePath, clock_gettime_nsec_np, host_statistics64, mach_host_self, sysctl,
    task_info, task_self_trap,
};
use crate::ffi::libc_ext::{
    chdir, getcwd, getenv, gethostname, getloadavg, getpid, getppid, getpriority, if_indextoname,
    realpath, setenv, setpriority, sysconf, unsetenv,
};

unsafe fn clock_gettime(clk_id: c_int, tp: *mut Timespec) -> c_int {
    // SAFETY: Caller supplies a valid writable `Timespec` pointer.
    unsafe { libc_ext::clock_gettime(clk_id, tp.cast()) }
}
unsafe fn gettimeofday(tv: *mut Timeval, tz: *mut c_void) -> c_int {
    // SAFETY: Caller supplies a valid writable `Timeval` pointer.
    unsafe { libc_ext::gettimeofday(tv.cast(), tz) }
}
unsafe fn getrusage(who: c_int, usage: *mut SysRusage) -> c_int {
    // SAFETY: Caller supplies a valid writable `SysRusage` pointer.
    unsafe { libc_ext::getrusage(who, usage.cast()) }
}
unsafe fn uname(buf: *mut Utsname) -> c_int {
    // SAFETY: Caller supplies a valid writable `Utsname` pointer.
    unsafe { libc_ext::uname(buf.cast()) }
}
unsafe fn getpwuid_r(
    uid: u32,
    pwd: *mut Passwd,
    buf: *mut c_char,
    buflen: usize,
    result: *mut *mut Passwd,
) -> c_int {
    // SAFETY: Caller supplies valid writable `Passwd`, buffer, and out-pointer.
    unsafe { libc_ext::getpwuid_r(uid, pwd.cast(), buf, buflen, result.cast()) }
}
#[cfg(target_os = "linux")]
unsafe fn readlink(path: *const c_char, buf: *mut c_char, bufsiz: usize) -> isize {
    // SAFETY: Caller supplies valid NUL-terminated `path` and writable `buf`.
    unsafe { libc_ext::readlink(path.cast(), buf.cast(), bufsiz) }
}

// --- Version ---

pub fn uv_version() -> u32 {
    UV_VERSION_HEX
}

pub fn uv_version_string() -> *const c_char {
    UV_VERSION_STR.as_ptr()
}

// --- Time ---

pub fn uv_hrtime() -> u64 {
    #[cfg(target_os = "macos")]
    {
        const CLOCK_UPTIME_RAW: c_int = 8;
        // SAFETY: `clock_gettime_nsec_np` is a stateless macOS clock query.
        unsafe { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) }
    }
    #[cfg(target_os = "linux")]
    {
        const CLOCK_MONOTONIC: c_int = 1;
        let mut ts = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `ts` is writable.
        unsafe {
            let _ = clock_gettime(CLOCK_MONOTONIC, &mut ts);
        }
        (ts.tv_sec as u64)
            .saturating_mul(1_000_000_000)
            .saturating_add(ts.tv_nsec as u64)
    }
}

pub fn uv_sleep(msec: u32) {
    std::thread::sleep(Duration::from_millis(u64::from(msec)));
}

/// # Safety
/// `ts` must point to writable `uv_timespec64_t` (`{ i64, i32 }`).
pub unsafe fn uv_clock_gettime(clock_id: i32, ts: *mut c_void) -> i32 {
    if ts.is_null() {
        return -EINVAL;
    }
    let sys_clk = match clock_id {
        0 => {
            #[cfg(target_os = "macos")]
            {
                6 // CLOCK_MONOTONIC on macOS
            }
            #[cfg(target_os = "linux")]
            {
                1 // CLOCK_MONOTONIC on Linux
            }
        }
        1 => 0, // CLOCK_REALTIME on both macOS and Linux
        _ => return -EINVAL,
    };
    let mut raw = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `raw` and `ts` are valid writable pointers.
    unsafe {
        if clock_gettime(sys_clk, &mut raw) != 0 {
            return last_errno();
        }
        ts.cast::<UvTimespec64>().write(UvTimespec64 {
            tv_sec: raw.tv_sec,
            tv_nsec: raw.tv_nsec as i32,
        });
    }
    0
}

/// # Safety
/// `tv` must point to writable `uv_timeval64_t` (`{ i64, i32 }`).
pub unsafe fn uv_gettimeofday(tv: *mut c_void) -> i32 {
    if tv.is_null() {
        return -EINVAL;
    }
    let mut raw = Timeval {
        tv_sec: 0,
        tv_usec: 0,
    };
    // SAFETY: `raw` and `tv` are valid writable pointers.
    unsafe {
        if gettimeofday(&mut raw, ptr::null_mut()) != 0 {
            return last_errno();
        }
        #[allow(clippy::unnecessary_cast)]
        tv.cast::<UvTimeval64>().write(UvTimeval64 {
            tv_sec: raw.tv_sec,
            tv_usec: raw.tv_usec as i32,
        });
    }
    0
}

// --- Memory ---

pub fn uv_get_total_memory() -> u64 {
    #[cfg(target_os = "macos")]
    {
        const CTL_HW: c_int = 6;
        const HW_MEMSIZE: c_int = 24;
        let mib = [CTL_HW, HW_MEMSIZE];
        let mut info: u64 = 0;
        let mut size = core::mem::size_of::<u64>();
        // SAFETY: `mib` has 2 ints, `info` is writable for `size` bytes.
        let rc = unsafe {
            sysctl(
                mib.as_ptr(),
                2,
                (&raw mut info).cast(),
                &mut size,
                ptr::null_mut(),
                0,
            )
        };
        if rc == 0 { info } else { 0 }
    }
    #[cfg(target_os = "linux")]
    {
        const SC_PAGESIZE: c_int = 30;
        const SC_PHYS_PAGES: c_int = 85;
        // SAFETY: Stateless POSIX sysconf queries.
        unsafe {
            let pages = sysconf(SC_PHYS_PAGES);
            let page_sz = sysconf(SC_PAGESIZE);
            if pages > 0 && page_sz > 0 {
                (pages as u64).saturating_mul(page_sz as u64)
            } else {
                0
            }
        }
    }
}

pub fn uv_get_free_memory() -> u64 {
    #[cfg(target_os = "macos")]
    {
        const HOST_VM_INFO64: c_int = 4;
        const SC_PAGESIZE: c_int = 29;
        #[repr(C)]
        struct VmStat64 {
            free_count: u32,
            active_count: u32,
            inactive_count: u32,
            wire_count: u32,
            rest: [u64; 24],
        }
        let mut stat = MaybeUninit::<VmStat64>::zeroed();
        let mut count = (core::mem::size_of::<VmStat64>() / core::mem::size_of::<u32>()) as c_uint;
        // SAFETY: `stat` is large enough for `vm_statistics64_data_t`.
        unsafe {
            if host_statistics64(
                mach_host_self(),
                HOST_VM_INFO64,
                stat.as_mut_ptr().cast(),
                &mut count,
            ) != 0
            {
                return 0;
            }
            let s = stat.assume_init();
            let page_sz = sysconf(SC_PAGESIZE).max(0) as u64;
            (u64::from(s.free_count) + u64::from(s.inactive_count)).saturating_mul(page_sz)
        }
    }
    #[cfg(target_os = "linux")]
    {
        const SC_PAGESIZE: c_int = 30;
        const SC_AVPHYS_PAGES: c_int = 86;
        // SAFETY: Stateless POSIX sysconf queries.
        unsafe {
            let pages = sysconf(SC_AVPHYS_PAGES);
            let page_sz = sysconf(SC_PAGESIZE);
            if pages > 0 && page_sz > 0 {
                (pages as u64).saturating_mul(page_sz as u64)
            } else {
                0
            }
        }
    }
}

pub fn uv_get_constrained_memory() -> u64 {
    #[cfg(target_os = "linux")]
    {
        for path in [
            "/sys/fs/cgroup/memory.max",
            "/sys/fs/cgroup/memory/memory.limit_in_bytes",
        ] {
            if let Ok(raw) = std::fs::read_to_string(path) {
                let s = raw.trim();
                if s == "max" {
                    return 0;
                }
                if let Ok(limit) = s.parse::<u64>() {
                    // Ignore kernel sentinel values >= total physical memory.
                    let total = uv_get_total_memory();
                    if limit > 0 && (total == 0 || limit < total) {
                        return limit;
                    }
                    return 0;
                }
            }
        }
        0
    }
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}

pub fn uv_get_available_memory() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let avail = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|content| {
                content.lines().find_map(|line| {
                    let rest = line.strip_prefix("MemAvailable:")?;
                    let kib = rest.split_whitespace().next()?.parse::<u64>().ok()?;
                    Some(kib.saturating_mul(1024))
                })
            })
            .unwrap_or_else(uv_get_free_memory);
        let constrained = uv_get_constrained_memory();
        if constrained > 0 {
            avail.min(constrained)
        } else {
            avail
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        uv_get_free_memory()
    }
}

/// # Safety
/// `rss` must point to writable `usize`.
pub unsafe fn uv_resident_set_memory(rss: *mut usize) -> i32 {
    if rss.is_null() {
        return -EINVAL;
    }
    #[cfg(target_os = "macos")]
    {
        // libuv 1.52.1 (pinned by 0.12.6): `task_info(TASK_BASIC_INFO)` and its `resident_size`.
        // `TASK_BASIC_INFO` on LP64: `TASK_BASIC_INFO_64`, which arm64 defines as `_64_2` (18).
        const TASK_BASIC_INFO_64: c_uint = if cfg!(target_arch = "aarch64") { 18 } else { 5 };
        #[repr(C, packed(4))]
        struct TaskBasicInfo64 {
            suspend_count: i32,
            virtual_size: u64,
            resident_size: u64,
            user_time: [i32; 2],
            system_time: [i32; 2],
            policy: i32,
        }
        const _: () = assert!(core::mem::size_of::<TaskBasicInfo64>() == 40);
        let mut info = MaybeUninit::<TaskBasicInfo64>::zeroed();
        let mut count =
            (core::mem::size_of::<TaskBasicInfo64>() / core::mem::size_of::<u32>()) as c_uint;
        // SAFETY: `info` is `task_basic_info_64_data_t` (packed to 4, 10 words) and `count` is
        // `TASK_BASIC_INFO_64_COUNT`.
        unsafe {
            if task_info(
                task_self_trap(),
                TASK_BASIC_INFO_64,
                info.as_mut_ptr().cast(),
                &mut count,
            ) != 0
            {
                return -EINVAL;
            }
            *rss = info.assume_init().resident_size as usize;
        }
        0
    }
    #[cfg(target_os = "linux")]
    {
        const SC_PAGESIZE: c_int = 30;
        let Ok(content) = std::fs::read_to_string("/proc/self/statm") else {
            return -ENOENT;
        };
        let Some(pages) = content
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<usize>().ok())
        else {
            return -EINVAL;
        };
        // SAFETY: Stateless POSIX sysconf query; `rss` is writable.
        unsafe {
            let page_sz = sysconf(SC_PAGESIZE).max(0) as usize;
            *rss = pages.saturating_mul(page_sz);
        }
        0
    }
}

// --- System & Paths ---

/// # Safety
/// `uptime` must point to writable `f64`.
pub unsafe fn uv_uptime(uptime: *mut f64) -> i32 {
    if uptime.is_null() {
        return -EINVAL;
    }
    #[cfg(target_os = "macos")]
    {
        const CTL_KERN: c_int = 1;
        const KERN_BOOTTIME: c_int = 21;
        let mib = [CTL_KERN, KERN_BOOTTIME];
        let mut boottime = Timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut size = core::mem::size_of::<Timeval>();
        let mut now = Timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        // SAFETY: `boottime`, `now`, and `uptime` are valid writable pointers.
        unsafe {
            if sysctl(
                mib.as_ptr(),
                2,
                (&raw mut boottime).cast(),
                &mut size,
                ptr::null_mut(),
                0,
            ) != 0
            {
                return last_errno();
            }
            if gettimeofday(&mut now, ptr::null_mut()) != 0 {
                return last_errno();
            }
            let diff = (now.tv_sec - boottime.tv_sec) as f64
                + (now.tv_usec - boottime.tv_usec) as f64 / 1_000_000.0;
            *uptime = diff.max(0.0);
        }
        0
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(content) = std::fs::read_to_string("/proc/uptime") else {
            return -ENOENT;
        };
        let Some(secs) = content
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<f64>().ok())
        else {
            return -EINVAL;
        };
        // SAFETY: `uptime` is writable.
        unsafe { *uptime = secs };
        0
    }
}

/// # Safety
/// `avg` must point to 3 writable `f64`s.
pub unsafe fn uv_loadavg(avg: *mut f64) {
    if avg.is_null() {
        return;
    }
    // SAFETY: Caller provides `[f64; 3]`.
    unsafe {
        if getloadavg(avg, 3) != 3 {
            *avg = 0.0;
            *avg.add(1) = 0.0;
            *avg.add(2) = 0.0;
        }
    }
}

pub fn uv_available_parallelism() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32)
}

/// libuv's `UV__PATH_MAX`: the platform `PATH_MAX` (4096 on Linux, 1024 on Darwin and the BSDs).
const UV_PATH_MAX: usize = if cfg!(any(target_os = "linux", target_os = "android")) {
    4096
} else {
    1024
};

/// # Safety
/// `buf` must be writable for `*size` bytes.
pub unsafe extern "C" fn uv_cwd(buf: *mut u8, size: *mut usize) -> i32 {
    // libuv `uv_cwd`: `getcwd` straight into the caller's buffer; only when that is too small
    // (ERANGE) query an uninitialized scratch buffer to report the required size. Nothing is
    // zero-filled, which matters where a 4 KiB memset is slow (QEMU user-mode emulation).
    if buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `size` is valid and `buf` is writable for `*size` bytes.
    unsafe {
        if *size == 0 {
            return -EINVAL;
        }
        let mut scratch = core::mem::MaybeUninit::<[u8; 1 + UV_PATH_MAX]>::uninit();
        let mut out = buf;
        if getcwd(buf.cast(), *size).is_null() {
            let err = last_errno();
            if err != -ERANGE {
                return err;
            }
            out = scratch.as_mut_ptr().cast();
            if getcwd(out.cast(), 1 + UV_PATH_MAX).is_null() {
                return last_errno();
            }
        }
        let mut len = CStr::from_ptr(out.cast()).to_bytes().len();
        if len > 1 && *out.add(len - 1) == b'/' {
            len -= 1;
            *out.add(len) = 0;
        }
        if out != buf {
            *size = len + 1;
            return -ENOBUFS;
        }
        *size = len;
        0
    }
}

/// # Safety
/// `path` must be a valid NUL-terminated string.
pub unsafe fn uv_chdir(path: *const u8) -> i32 {
    if path.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies a NUL-terminated path.
    unsafe {
        if chdir(path.cast()) != 0 {
            last_errno()
        } else {
            0
        }
    }
}

/// # Safety
/// `buf` must be writable for `*size` bytes.
pub unsafe fn uv_exepath(buf: *mut u8, size: *mut usize) -> i32 {
    if buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    // SAFETY: `size` is valid and `buf` is writable for `*size` bytes.
    unsafe {
        let cap = *size;
        if cap == 0 {
            return -EINVAL;
        }
        #[cfg(target_os = "linux")]
        {
            if cap == 1 {
                *buf = 0;
                *size = 0;
                return 0;
            }
            // Some emulators report the full /proc/self/exe length even for a short buffer.
            const PATH_CAPACITY: usize = 4096;
            let mut scratch = MaybeUninit::<[u8; PATH_CAPACITY]>::uninit();
            let path = scratch.as_mut_ptr().cast::<u8>();
            let n = readlink(c"/proc/self/exe".as_ptr(), path.cast(), PATH_CAPACITY - 1);
            if n < 0 {
                return last_errno();
            }
            let copy_len = (n as usize).min(PATH_CAPACITY - 1).min(cap - 1);
            ptr::copy_nonoverlapping(path, buf, copy_len);
            *buf.add(copy_len) = 0;
            *size = copy_len;
            0
        }
        #[cfg(target_os = "macos")]
        {
            let mut raw_buf = vec![0u8; 4096];
            let mut sz = raw_buf.len() as u32;
            if _NSGetExecutablePath(raw_buf.as_mut_ptr().cast(), &mut sz) != 0 {
                raw_buf.resize(sz as usize + 1, 0);
                if _NSGetExecutablePath(raw_buf.as_mut_ptr().cast(), &mut sz) != 0 {
                    return -EINVAL;
                }
            }
            let mut resolved = [0u8; 4096];
            let path_bytes =
                if !realpath(raw_buf.as_ptr().cast(), resolved.as_mut_ptr().cast()).is_null() {
                    CStr::from_ptr(resolved.as_ptr().cast()).to_bytes().to_vec()
                } else {
                    CStr::from_ptr(raw_buf.as_ptr().cast()).to_bytes().to_vec()
                };
            let copy_len = path_bytes.len().min(cap - 1);
            ptr::copy_nonoverlapping(path_bytes.as_ptr(), buf, copy_len);
            *buf.add(copy_len) = 0;
            *size = copy_len;
            0
        }
    }
}

/// Query `getpwuid_r` with dynamic buffer doubling on `ERANGE` (matching libuv's `uv__getpwuid_r`).
unsafe fn lookup_passwd_r(
    uid: u32,
    pwd: &mut MaybeUninit<Passwd>,
    storage: &mut Vec<u8>,
) -> Result<*mut Passwd, i32> {
    let mut cap = 4096usize;
    loop {
        storage.resize(cap, 0);
        let mut res: *mut c_void = ptr::null_mut();
        // SAFETY: `pwd`, `storage`, and `res` are valid writable pointers.
        let rc = unsafe {
            libc_ext::getpwuid_r(
                uid,
                pwd.as_mut_ptr().cast(),
                storage.as_mut_ptr().cast(),
                storage.len(),
                &mut res,
            )
        };
        if rc == ERANGE && cap < 1024 * 1024 {
            cap *= 2;
            continue;
        }
        if rc != 0 {
            return Err(-rc);
        }
        if res.is_null() {
            return Err(-ENOENT);
        }
        return Ok(res.cast::<Passwd>());
    }
}

/// # Safety
/// `buf` must be writable for `*size` bytes.
pub unsafe extern "C" fn uv_os_homedir(buf: *mut u8, size: *mut usize) -> i32 {
    if buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    // SAFETY: `getenv` and `copy_str_enobufs` follow POSIX/libuv contracts.
    unsafe {
        let env = getenv(c"HOME".as_ptr());
        if !env.is_null() {
            let bytes = CStr::from_ptr(env).to_bytes();
            if !bytes.is_empty() {
                return copy_str_enobufs(bytes, buf, size);
            }
        }
        let mut pwd = MaybeUninit::<Passwd>::zeroed();
        let mut storage = Vec::new();
        let res = match lookup_passwd_r(libc_ext::getuid(), &mut pwd, &mut storage) {
            Ok(p) => p,
            Err(e) => return e,
        };
        if (*res).pw_dir.is_null() {
            return -ENOENT;
        }
        let dir = CStr::from_ptr((*res).pw_dir).to_bytes();
        copy_str_enobufs(dir, buf, size)
    }
}

/// # Safety
/// `buf` must be writable for `*size` bytes.
pub unsafe extern "C" fn uv_os_tmpdir(buf: *mut u8, size: *mut usize) -> i32 {
    if buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    // SAFETY: `getenv` returns static/env string or NULL.
    unsafe {
        let mut chosen: &[u8] = b"/tmp";
        for key in [c"TMPDIR", c"TMP", c"TEMP", c"TEMPDIR"] {
            let p = getenv(key.as_ptr());
            if !p.is_null() {
                let b = CStr::from_ptr(p).to_bytes();
                if !b.is_empty() {
                    chosen = b;
                    break;
                }
            }
        }
        while chosen.len() > 1 && chosen.ends_with(b"/") {
            chosen = &chosen[..chosen.len() - 1];
        }
        copy_str_enobufs(chosen, buf, size)
    }
}

/// # Safety
/// `buf` must be writable for `*size` bytes.
pub unsafe fn uv_os_gethostname(buf: *mut u8, size: *mut usize) -> i32 {
    if buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    let mut tmp = [0u8; 257];
    // SAFETY: `tmp` is writable for 256 bytes + NUL.
    unsafe {
        if gethostname(tmp.as_mut_ptr().cast(), tmp.len() - 1) != 0 {
            return last_errno();
        }
        tmp[256] = 0;
        let bytes = CStr::from_ptr(tmp.as_ptr().cast()).to_bytes();
        copy_str_enobufs(bytes, buf, size)
    }
}

pub fn uv_os_getpid() -> i32 {
    // SAFETY: Stateless POSIX syscall.
    unsafe { getpid() }
}

pub fn uv_os_getppid() -> i32 {
    // SAFETY: Stateless POSIX syscall.
    unsafe { getppid() }
}

// --- Environment ---

/// # Safety
/// `name` must be NUL-terminated; `buf` must be writable for `*size` bytes.
pub unsafe fn uv_os_getenv(name: *const u8, buf: *mut u8, size: *mut usize) -> i32 {
    if name.is_null() || buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `name` is NUL-terminated.
    unsafe {
        let val = getenv(name.cast());
        if val.is_null() {
            return -ENOENT;
        }
        let bytes = CStr::from_ptr(val).to_bytes();
        copy_str_enobufs(bytes, buf, size)
    }
}

/// # Safety
/// `name` and `value` must be NUL-terminated C strings.
pub unsafe fn uv_os_setenv(name: *const u8, value: *const u8) -> i32 {
    if name.is_null() || value.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies NUL-terminated strings.
    unsafe {
        if setenv(name.cast(), value.cast(), 1) != 0 {
            last_errno()
        } else {
            0
        }
    }
}

/// # Safety
/// `name` must be a NUL-terminated C string.
pub unsafe fn uv_os_unsetenv(name: *const u8) -> i32 {
    if name.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies a NUL-terminated string.
    unsafe {
        if unsetenv(name.cast()) != 0 {
            last_errno()
        } else {
            0
        }
    }
}

/// # Safety
/// `envitems` and `count` must be writable out-pointers; freed via [`uv_os_free_environ`].
pub unsafe fn uv_os_environ(envitems: *mut *mut c_void, count: *mut i32) -> i32 {
    if envitems.is_null() || count.is_null() {
        return -EINVAL;
    }
    // SAFETY: Reads process `environ` table and allocates copies via `libc_ext::malloc`.
    unsafe {
        #[cfg(target_os = "macos")]
        let envp = *libc_ext::_NSGetEnviron() as *const *const c_char;
        #[cfg(target_os = "linux")]
        let envp = libc_ext::environ as *const *const c_char;

        let mut pairs: Vec<(&[u8], &[u8])> = Vec::new();
        if !envp.is_null() {
            let mut cur = envp;
            while !(*cur).is_null() {
                let entry = CStr::from_ptr(*cur).to_bytes();
                if let Some(eq) = entry.iter().position(|&b| b == b'=') {
                    pairs.push((&entry[..eq], &entry[eq + 1..]));
                }
                cur = cur.add(1);
            }
        }
        let n = pairs.len();
        if n == 0 {
            *envitems = ptr::null_mut();
            *count = 0;
            return 0;
        }
        let arr = libc_ext::calloc(n, core::mem::size_of::<UvEnvItem>()).cast::<UvEnvItem>();
        if arr.is_null() {
            return -ENOMEM;
        }
        for (i, (k, v)) in pairs.into_iter().enumerate() {
            let kb = libc_ext::malloc(k.len() + 1).cast::<u8>();
            let vb = libc_ext::malloc(v.len() + 1).cast::<u8>();
            if kb.is_null() || vb.is_null() {
                if !kb.is_null() {
                    libc_ext::free(kb.cast());
                }
                if !vb.is_null() {
                    libc_ext::free(vb.cast());
                }
                uv_os_free_environ(arr.cast(), i as i32);
                return -ENOMEM;
            }
            ptr::copy_nonoverlapping(k.as_ptr(), kb, k.len());
            *kb.add(k.len()) = 0;
            ptr::copy_nonoverlapping(v.as_ptr(), vb, v.len());
            *vb.add(v.len()) = 0;
            arr.add(i).write(UvEnvItem {
                name: kb.cast(),
                value: vb.cast(),
            });
        }
        *envitems = arr.cast();
        *count = n as i32;
        0
    }
}

/// # Safety
/// `envitems` must have been returned by [`uv_os_environ`] with `count`.
pub unsafe fn uv_os_free_environ(envitems: *mut c_void, count: i32) {
    if envitems.is_null() {
        return;
    }
    // SAFETY: Frees each `name`/`value` buffer and the array allocated by `uv_os_environ`.
    unsafe {
        let arr = envitems.cast::<UvEnvItem>();
        for i in 0..count.max(0) as usize {
            let item = &*arr.add(i);
            if !item.name.is_null() {
                libc_ext::free(item.name.cast());
            }
            if !item.value.is_null() {
                libc_ext::free(item.value.cast());
            }
        }
        libc_ext::free(envitems);
    }
}

// --- Priority, Rusage, Title, Uname, Passwd, Interface Index ---

/// # Safety
/// `priority` must point to properly aligned, writable `i32`.
pub unsafe fn uv_os_getpriority(pid: i32, priority: *mut i32) -> i32 {
    if priority.is_null() {
        return -EINVAL;
    }
    clear_errno();
    // SAFETY: `getpriority(PRIO_PROCESS=0, pid)` with cleared errno.
    unsafe {
        let r = getpriority(0, pid as c_uint);
        if r == -1 {
            let e = raw_errno();
            if e != 0 {
                return -e;
            }
        }
        *priority = r;
    }
    0
}

pub fn uv_os_setpriority(pid: i32, priority: i32) -> i32 {
    // SAFETY: `setpriority(PRIO_PROCESS=0, pid, priority)`.
    unsafe {
        if setpriority(0, pid as c_uint, priority) != 0 {
            last_errno()
        } else {
            0
        }
    }
}

unsafe fn fill_rusage(who: c_int, out: *mut c_void) -> i32 {
    if out.is_null() {
        return -EINVAL;
    }
    let mut sys = MaybeUninit::<SysRusage>::zeroed();
    // SAFETY: `sys` and `out` are valid, properly aligned writable pointers.
    unsafe {
        if getrusage(who, sys.as_mut_ptr()) != 0 {
            return last_errno();
        }
        let s = sys.assume_init();
        // macOS `getrusage` reports `ru_maxrss` in bytes; libuv normalizes to KiB.
        #[cfg(target_os = "macos")]
        let maxrss = (s.ru_maxrss as u64) / 1024;
        #[cfg(target_os = "linux")]
        let maxrss = s.ru_maxrss as u64;
        out.cast::<UvRusage>().write(UvRusage {
            ru_utime: UvTimeval {
                tv_sec: s.ru_utime.tv_sec as c_long,
                tv_usec: s.ru_utime.tv_usec as c_long,
            },
            ru_stime: UvTimeval {
                tv_sec: s.ru_stime.tv_sec as c_long,
                tv_usec: s.ru_stime.tv_usec as c_long,
            },
            ru_maxrss: maxrss,
            ru_ixrss: s.ru_ixrss as u64,
            ru_idrss: s.ru_idrss as u64,
            ru_isrss: s.ru_isrss as u64,
            ru_minflt: s.ru_minflt as u64,
            ru_majflt: s.ru_majflt as u64,
            ru_nswap: s.ru_nswap as u64,
            ru_inblock: s.ru_inblock as u64,
            ru_oublock: s.ru_oublock as u64,
            ru_msgsnd: s.ru_msgsnd as u64,
            ru_msgrcv: s.ru_msgrcv as u64,
            ru_nsignals: s.ru_nsignals as u64,
            ru_nvcsw: s.ru_nvcsw as u64,
            ru_nivcsw: s.ru_nivcsw as u64,
        });
    }
    0
}

/// # Safety
/// `rusage` must point to properly aligned, writable `uv_rusage_t`.
pub unsafe fn uv_getrusage(rusage: *mut c_void) -> i32 {
    // SAFETY: `RUSAGE_SELF = 0` on both macOS and Linux.
    unsafe { fill_rusage(0, rusage) }
}

/// # Safety
/// `rusage` must point to properly aligned, writable `uv_rusage_t`.
pub unsafe fn uv_getrusage_thread(rusage: *mut c_void) -> i32 {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `RUSAGE_THREAD = 1` on Linux.
        unsafe { fill_rusage(1, rusage) }
    }
    #[cfg(target_os = "macos")]
    {
        if rusage.is_null() {
            return -EINVAL;
        }
        const THREAD_BASIC_INFO: c_uint = 3;
        #[repr(C)]
        struct MachTimeValue {
            seconds: i32,
            microseconds: i32,
        }
        #[repr(C)]
        struct ThreadBasicInfo {
            user_time: MachTimeValue,
            system_time: MachTimeValue,
            cpu_usage: i32,
            policy: i32,
            run_state: i32,
            flags: i32,
            suspend_count: i32,
            sleep_time: i32,
        }
        let mut info = MaybeUninit::<ThreadBasicInfo>::zeroed();
        let mut count =
            (core::mem::size_of::<ThreadBasicInfo>() / core::mem::size_of::<u32>()) as c_uint;
        // SAFETY: `info` matches `thread_basic_info_data_t`; `rusage` is aligned and writable.
        unsafe {
            let thread = libc_ext::mach_thread_self();
            let kr = libc_ext::thread_info(
                thread,
                THREAD_BASIC_INFO,
                info.as_mut_ptr().cast(),
                &mut count,
            );
            let _ = libc_ext::mach_port_deallocate(libc_ext::task_self_trap(), thread);
            if kr != 0 {
                return -EINVAL;
            }
            let ti = info.assume_init();
            rusage.cast::<UvRusage>().write(UvRusage {
                ru_utime: UvTimeval {
                    tv_sec: c_long::from(ti.user_time.seconds),
                    tv_usec: c_long::from(ti.user_time.microseconds),
                },
                ru_stime: UvTimeval {
                    tv_sec: c_long::from(ti.system_time.seconds),
                    tv_usec: c_long::from(ti.system_time.microseconds),
                },
                ru_maxrss: 0,
                ru_ixrss: 0,
                ru_idrss: 0,
                ru_isrss: 0,
                ru_minflt: 0,
                ru_majflt: 0,
                ru_nswap: 0,
                ru_inblock: 0,
                ru_oublock: 0,
                ru_msgsnd: 0,
                ru_msgrcv: 0,
                ru_nsignals: 0,
                ru_nvcsw: 0,
                ru_nivcsw: 0,
            });
        }
        0
    }
}

fn process_title_store() -> &'static Mutex<String> {
    static TITLE: OnceLock<Mutex<String>> = OnceLock::new();
    TITLE.get_or_init(|| {
        let initial = std::env::args().next().unwrap_or_default();
        Mutex::new(initial)
    })
}

/// # Safety
/// `buf` must be writable for `size` bytes.
pub unsafe fn uv_get_process_title(buf: *mut c_char, size: usize) -> i32 {
    if buf.is_null() || size == 0 {
        return -EINVAL;
    }
    let title = process_title_store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let bytes = title.as_bytes();
    if bytes.len() + 1 > size {
        return -ENOBUFS;
    }
    // SAFETY: `buf` is writable for `size >= bytes.len() + 1`.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast::<u8>(), bytes.len());
        *buf.add(bytes.len()) = 0;
    }
    0
}

/// # Safety
/// `title` must be a valid NUL-terminated C string.
pub unsafe fn uv_set_process_title(title: *const c_char) -> i32 {
    if title.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies a NUL-terminated C string.
    let s = unsafe { CStr::from_ptr(title) }
        .to_string_lossy()
        .into_owned();
    let mut guard = process_title_store()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = s;
    0
}

/// # Safety
/// `name` must point to writable `uv_utsname_t` (`[[u8; 256]; 4]`).
pub unsafe fn uv_os_uname(name: *mut c_void) -> i32 {
    if name.is_null() {
        return -EINVAL;
    }
    let mut uts = MaybeUninit::<Utsname>::zeroed();
    // SAFETY: `uts` and `name` are valid writable buffers.
    unsafe {
        if uname(uts.as_mut_ptr()) != 0 {
            return last_errno();
        }
        let u = uts.assume_init();
        let out = &mut *name.cast::<[[u8; 256]; 4]>();
        for (dst, src_ptr) in out.iter_mut().zip([
            u.sysname.as_ptr(),
            u.release.as_ptr(),
            u.version.as_ptr(),
            u.machine.as_ptr(),
        ]) {
            dst.fill(0);
            let bytes = CStr::from_ptr(src_ptr.cast()).to_bytes();
            let n = bytes.len().min(255);
            dst[..n].copy_from_slice(&bytes[..n]);
        }
    }
    0
}

/// # Safety
/// `pwd` must point to properly aligned, writable `uv_passwd_t`; freed via [`uv_os_free_passwd`].
pub unsafe fn uv_os_get_passwd(pwd: *mut c_void) -> i32 {
    if pwd.is_null() {
        return -EINVAL;
    }
    // SAFETY: Populates `UvPasswd` with `libc_ext::malloc`-owned strings.
    unsafe {
        let mut sys = MaybeUninit::<Passwd>::zeroed();
        let mut buf = Vec::new();
        let res = match lookup_passwd_r(libc_ext::getuid(), &mut sys, &mut buf) {
            Ok(p) => p,
            Err(e) => return e,
        };
        let p = &*res;
        if p.pw_name.is_null() {
            return -ENOENT;
        }
        let dup_opt = |src: *const c_char| -> Result<*mut c_char, i32> {
            if src.is_null() {
                return Ok(ptr::null_mut());
            }
            let bytes = CStr::from_ptr(src).to_bytes();
            let dst = libc_ext::malloc(bytes.len() + 1).cast::<u8>();
            if dst.is_null() {
                return Err(-ENOMEM);
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
            *dst.add(bytes.len()) = 0;
            Ok(dst.cast())
        };
        let username = match dup_opt(p.pw_name) {
            Ok(ptr) => ptr,
            Err(e) => return e,
        };
        let shell = match dup_opt(p.pw_shell) {
            Ok(ptr) => ptr,
            Err(e) => {
                libc_ext::free(username.cast());
                return e;
            }
        };
        let homedir = match dup_opt(p.pw_dir) {
            Ok(ptr) => ptr,
            Err(e) => {
                libc_ext::free(username.cast());
                if !shell.is_null() {
                    libc_ext::free(shell.cast());
                }
                return e;
            }
        };
        pwd.cast::<UvPasswd>().write(UvPasswd {
            username,
            uid: c_ulong::from(p.pw_uid),
            gid: c_ulong::from(p.pw_gid),
            shell,
            homedir,
        });
    }
    0
}

/// # Safety
/// `pwd` must have been populated by [`uv_os_get_passwd`].
pub unsafe fn uv_os_free_passwd(pwd: *mut c_void) {
    if pwd.is_null() {
        return;
    }
    // SAFETY: Frees strings allocated by `uv_os_get_passwd`.
    unsafe {
        let p = &mut *pwd.cast::<UvPasswd>();
        for field in [&mut p.username, &mut p.shell, &mut p.homedir] {
            if !field.is_null() {
                libc_ext::free((*field).cast());
                *field = ptr::null_mut();
            }
        }
    }
}

/// # Safety
/// `buf` must be writable for `*size` bytes.
pub unsafe fn uv_if_indextoname(ifindex: u32, buf: *mut c_char, size: *mut usize) -> i32 {
    if buf.is_null() || size.is_null() {
        return -EINVAL;
    }
    let mut tmp = [0u8; 64];
    // SAFETY: `tmp` is larger than `IF_NAMESIZE` (16).
    unsafe {
        if if_indextoname(ifindex, tmp.as_mut_ptr().cast()).is_null() {
            return -ENXIO;
        }
        let bytes = CStr::from_ptr(tmp.as_ptr().cast()).to_bytes();
        copy_str_enobufs(bytes, buf.cast(), size)
    }
}

/// # Safety
/// `buf` must be writable for `*size` bytes.
pub unsafe fn uv_if_indextoiid(ifindex: u32, buf: *mut c_char, size: *mut usize) -> i32 {
    // On Unix, `uv_if_indextoiid` is identical to `uv_if_indextoname`.
    // SAFETY: Same preconditions as `uv_if_indextoname`.
    unsafe { uv_if_indextoname(ifindex, buf, size) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn exepath_writes_at_most_capacity_and_reports_written_length() {
        let mut buffer = [0xff; 4];
        // SAFETY: Each declared capacity is at most the length of the writable buffer.
        unsafe {
            let mut size = 0;
            assert_eq!(uv_exepath(buffer.as_mut_ptr(), &mut size), -EINVAL);
            assert_eq!(size, 0);
            assert_eq!(buffer, [0xff; 4]);

            size = 1;
            assert_eq!(uv_exepath(buffer.as_mut_ptr(), &mut size), 0);
            assert_eq!(size, 0);
            assert_eq!(buffer, [0, 0xff, 0xff, 0xff]);

            size = 3;
            assert_eq!(uv_exepath(buffer.as_mut_ptr(), &mut size), 0);
            assert_eq!(size, 2);
            assert_eq!(buffer[0], b'/');
            assert_eq!(buffer[2..], [0, 0xff]);
        }
    }

    #[test]
    fn stateless_os_queries_succeed() {
        assert_eq!(uv_version(), 0x01_34_01);
        assert!(uv_hrtime() > 0);
        assert!(uv_get_total_memory() > 0);
        assert!(uv_available_parallelism() >= 1);
        assert!(uv_os_getpid() > 0);
        assert!(uv_os_getppid() > 0);

        let mut rss = 0usize;
        let mut up = 0.0f64;
        let mut avg = [0.0f64; 3];
        let mut cwd_buf = [0u8; 1024];
        let mut cwd_sz = cwd_buf.len();
        let mut exe_buf = [0u8; 1024];
        let mut exe_sz = exe_buf.len();
        let mut uts = [[0u8; 256]; 4];
        // SAFETY: All buffers are properly sized and initialized.
        unsafe {
            assert_eq!(uv_resident_set_memory(&mut rss), 0);
            assert!(rss > 0);
            assert_eq!(uv_uptime(&mut up), 0);
            assert!(up > 0.0);
            uv_loadavg(avg.as_mut_ptr());
            assert_eq!(uv_cwd(cwd_buf.as_mut_ptr(), &mut cwd_sz), 0);
            assert!(cwd_sz > 0);
            assert_eq!(uv_exepath(exe_buf.as_mut_ptr(), &mut exe_sz), 0);
            assert!(exe_sz > 0);
            assert_eq!(uv_os_uname(uts.as_mut_ptr().cast()), 0);
            assert!(!CStr::from_ptr(uts[0].as_ptr().cast()).to_bytes().is_empty());

            // `cap == 0` must return `-EINVAL` without modifying `*size`;
            // `cap == 1` must return `-ENOBUFS` and write `len + 1`.
            let mut small = [0u8; 4];
            let mut z = 0usize;
            assert_eq!(uv_cwd(small.as_mut_ptr(), &mut z), -EINVAL);
            assert_eq!(z, 0);
            let mut one = 1usize;
            assert_eq!(uv_cwd(small.as_mut_ptr(), &mut one), -ENOBUFS);
            assert!(one > 1);

            let mut ru = MaybeUninit::<UvRusage>::zeroed();
            assert_eq!(uv_getrusage(ru.as_mut_ptr().cast()), 0);
            let ru = ru.assume_init();
            assert!(ru.ru_maxrss > 0);
            #[cfg(target_os = "macos")]
            assert!(ru.ru_maxrss < (rss as u64 / 1024).saturating_mul(64));

            let mut tru = MaybeUninit::<UvRusage>::zeroed();
            assert_eq!(uv_getrusage_thread(tru.as_mut_ptr().cast()), 0);
            #[cfg(target_os = "macos")]
            assert_eq!(tru.assume_init().ru_maxrss, 0);
        }
    }
}
