//! Pure Rust stateless OS, time, memory, environment, and system-query primitives
//! replacing `libuv` OS functions.

use core::ffi::{CStr, c_char, c_int, c_long, c_uint, c_void};
use core::ptr;
use std::ffi::CString;
use std::time::Duration;

use crate::ffi::libc_ext;

const EINVAL: i32 = 22;
const ENOENT: i32 = 2;
const ERANGE: i32 = 34;
const ENOBUFS: i32 = if cfg!(target_os = "macos") { 55 } else { 105 };
const ENXIO: i32 = 6;

const UV_VERSION_HEX: u32 = 0x01_34_01; // 1.52.1, pinned by Neovim 0.12.6 (cmake.deps/deps.txt)

fn raw_errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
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

#[cfg(target_os = "linux")]
#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: c_long,
}

#[repr(C)]
#[derive(Default)]
struct Timeval {
    tv_sec: i64,
    #[cfg(target_os = "macos")]
    tv_usec: c_int,
    #[cfg(target_os = "linux")]
    tv_usec: c_long,
}

#[repr(C)]
#[derive(Default)]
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

#[derive(Default)]
pub struct UvTimeval {
    pub tv_sec: c_long,
    pub tv_usec: c_long,
}

#[derive(Default)]
pub struct UvRusage {
    pub ru_utime: UvTimeval,
    pub ru_stime: UvTimeval,
    pub ru_maxrss: u64,
    pub ru_ixrss: u64,
    pub ru_idrss: u64,
    pub ru_isrss: u64,
    pub ru_minflt: u64,
    pub ru_majflt: u64,
    pub ru_nswap: u64,
    pub ru_inblock: u64,
    pub ru_oublock: u64,
    pub ru_msgsnd: u64,
    pub ru_msgrcv: u64,
    pub ru_nsignals: u64,
    pub ru_nvcsw: u64,
    pub ru_nivcsw: u64,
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
impl Default for Utsname {
    fn default() -> Self {
        Self {
            sysname: [0; 256],
            nodename: [0; 256],
            release: [0; 256],
            version: [0; 256],
            machine: [0; 256],
        }
    }
}

#[cfg(target_os = "linux")]
impl Default for Utsname {
    fn default() -> Self {
        Self {
            sysname: [0; 65],
            nodename: [0; 65],
            release: [0; 65],
            version: [0; 65],
            machine: [0; 65],
            domainname: [0; 65],
        }
    }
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

#[cfg(target_os = "macos")]
impl Default for Passwd {
    fn default() -> Self {
        Self {
            pw_name: ptr::null_mut(),
            pw_passwd: ptr::null_mut(),
            pw_uid: 0,
            pw_gid: 0,
            pw_change: 0,
            pw_class: ptr::null_mut(),
            pw_gecos: ptr::null_mut(),
            pw_dir: ptr::null_mut(),
            pw_shell: ptr::null_mut(),
            pw_expire: 0,
        }
    }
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

#[cfg(target_os = "linux")]
impl Default for Passwd {
    fn default() -> Self {
        Self {
            pw_name: ptr::null_mut(),
            pw_passwd: ptr::null_mut(),
            pw_uid: 0,
            pw_gid: 0,
            pw_gecos: ptr::null_mut(),
            pw_dir: ptr::null_mut(),
            pw_shell: ptr::null_mut(),
        }
    }
}

#[cfg(target_os = "macos")]
use crate::ffi::libc_ext::{
    clock_gettime_nsec_np, host_statistics64, mach_host_self, sysctl, task_info, task_self_trap,
};
use crate::ffi::libc_ext::{
    gethostname, getloadavg, getppid, getpriority, if_indextoname, setenv, setpriority, sysconf,
    unsetenv,
};

// --- Version ---

pub fn uv_version() -> u32 {
    UV_VERSION_HEX
}

// --- Time ---

pub fn uv_hrtime() -> u64 {
    #[cfg(target_os = "macos")]
    {
        const CLOCK_UPTIME_RAW: c_int = 8;
        clock_gettime_nsec_np(CLOCK_UPTIME_RAW)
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
            let _ = libc_ext::clock_gettime(CLOCK_MONOTONIC, (&raw mut ts).cast());
        }
        (ts.tv_sec as u64)
            .saturating_mul(1_000_000_000)
            .saturating_add(ts.tv_nsec as u64)
    }
}

pub fn uv_sleep(msec: u32) {
    std::thread::sleep(Duration::from_millis(u64::from(msec)));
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
        let pages = sysconf(SC_PHYS_PAGES);
        let page_sz = sysconf(SC_PAGESIZE);
        if pages > 0 && page_sz > 0 {
            (pages as u64).saturating_mul(page_sz as u64)
        } else {
            0
        }
    }
}

pub fn uv_get_free_memory() -> u64 {
    #[cfg(target_os = "macos")]
    {
        const HOST_VM_INFO64: c_int = 4;
        const SC_PAGESIZE: c_int = 29;
        #[repr(C)]
        #[derive(Default)]
        struct VmStat64 {
            free_count: u32,
            active_count: u32,
            inactive_count: u32,
            wire_count: u32,
            rest: [u64; 24],
        }
        let mut stat = VmStat64::default();
        let mut count = (core::mem::size_of::<VmStat64>() / core::mem::size_of::<u32>()) as c_uint;
        // SAFETY: `stat` is large enough for `vm_statistics64_data_t`.
        let ok = unsafe {
            host_statistics64(
                mach_host_self(),
                HOST_VM_INFO64,
                (&raw mut stat).cast(),
                &mut count,
            ) == 0
        };
        if !ok {
            return 0;
        }
        let page_sz = sysconf(SC_PAGESIZE).max(0) as u64;
        (u64::from(stat.free_count) + u64::from(stat.inactive_count)).saturating_mul(page_sz)
    }
    #[cfg(target_os = "linux")]
    {
        const SC_PAGESIZE: c_int = 30;
        const SC_AVPHYS_PAGES: c_int = 86;
        let pages = sysconf(SC_AVPHYS_PAGES);
        let page_sz = sysconf(SC_PAGESIZE);
        if pages > 0 && page_sz > 0 {
            (pages as u64).saturating_mul(page_sz as u64)
        } else {
            0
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

/// Query the current process's resident set size in bytes.
pub fn resident_set_memory() -> Result<usize, i32> {
    #[cfg(target_os = "macos")]
    {
        // libuv 1.52.1 (pinned by 0.12.6): `task_info(TASK_BASIC_INFO)` and its `resident_size`.
        // `TASK_BASIC_INFO` on LP64: `TASK_BASIC_INFO_64`, which arm64 defines as `_64_2` (18).
        const TASK_BASIC_INFO_64: c_uint = if cfg!(target_arch = "aarch64") { 18 } else { 5 };
        #[repr(C, packed(4))]
        #[derive(Default)]
        struct TaskBasicInfo64 {
            suspend_count: i32,
            virtual_size: u64,
            resident_size: u64,
            user_time: [i32; 2],
            system_time: [i32; 2],
            policy: i32,
        }
        const _: () = assert!(core::mem::size_of::<TaskBasicInfo64>() == 40);
        let mut info = TaskBasicInfo64::default();
        let mut count =
            (core::mem::size_of::<TaskBasicInfo64>() / core::mem::size_of::<u32>()) as c_uint;
        // SAFETY: `info` is `task_basic_info_64_data_t` (packed to 4, 10 words) and `count` is
        // `TASK_BASIC_INFO_64_COUNT`.
        let kr = unsafe {
            task_info(
                task_self_trap(),
                TASK_BASIC_INFO_64,
                (&raw mut info).cast(),
                &mut count,
            )
        };
        if kr != 0 {
            return Err(-EINVAL);
        }
        Ok(info.resident_size as usize)
    }
    #[cfg(target_os = "linux")]
    {
        const SC_PAGESIZE: c_int = 30;
        let Ok(content) = std::fs::read_to_string("/proc/self/statm") else {
            return Err(-ENOENT);
        };
        let Some(pages) = content
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<usize>().ok())
        else {
            return Err(-EINVAL);
        };
        let page_sz = sysconf(SC_PAGESIZE).max(0) as usize;
        Ok(pages.saturating_mul(page_sz))
    }
}

// --- System & Paths ---

/// Query system uptime in seconds.
pub fn uptime() -> Result<f64, i32> {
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
        // SAFETY: `boottime` and `now` are valid writable `Timeval` buffers.
        let ok = unsafe {
            sysctl(
                mib.as_ptr(),
                2,
                (&raw mut boottime).cast(),
                &mut size,
                ptr::null_mut(),
                0,
            ) == 0
                && libc_ext::gettimeofday((&raw mut now).cast(), ptr::null_mut()) == 0
        };
        if !ok {
            return Err(last_errno());
        }
        let diff = (now.tv_sec - boottime.tv_sec) as f64
            + (now.tv_usec - boottime.tv_usec) as f64 / 1_000_000.0;
        Ok(diff.max(0.0))
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(content) = std::fs::read_to_string("/proc/uptime") else {
            return Err(-ENOENT);
        };
        content
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .ok_or(-EINVAL)
    }
}

/// The load of the last 1, 5 and 15 minutes; zeros when the system does not say.
pub fn load_average() -> [f64; 3] {
    let mut avg = [0.0; 3];
    // SAFETY: `avg` has room for the three samples that are asked for.
    if unsafe { getloadavg(avg.as_mut_ptr(), 3) } == 3 {
        avg
    } else {
        [0.0; 3]
    }
}

pub fn uv_available_parallelism() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32)
}

/// The account of the user, as the password database gives it.
pub struct PasswdRecord {
    pub username: CString,
    pub uid: u32,
    pub gid: u32,
    pub shell: Option<CString>,
    pub homedir: Option<CString>,
}

/// Query `getpwuid_r` for the current user with dynamic buffer doubling on `ERANGE`
/// (matching libuv's `uv__getpwuid_r`).
pub fn current_passwd() -> Result<PasswdRecord, i32> {
    let mut pwd = Passwd::default();
    let mut storage = Vec::new();
    let mut cap = 4096usize;
    loop {
        storage.resize(cap, 0);
        let mut res: *mut c_void = ptr::null_mut();
        // SAFETY: `pwd`, `storage`, and `res` are valid writable pointers; if `res` is non-null
        // on success, its `pw_*` C-string fields point into `storage` for the duration of this call.
        unsafe {
            let uid = libc_ext::getuid();
            let rc = libc_ext::getpwuid_r(
                uid,
                (&raw mut pwd).cast(),
                storage.as_mut_ptr().cast(),
                storage.len(),
                &mut res,
            );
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
            let p = &*res.cast::<Passwd>();
            if p.pw_name.is_null() {
                return Err(-ENOENT);
            }
            let copy_opt = |src: *const c_char| -> Option<CString> {
                (!src.is_null()).then(|| CStr::from_ptr(src).to_owned())
            };
            return Ok(PasswdRecord {
                username: CStr::from_ptr(p.pw_name).to_owned(),
                uid: p.pw_uid,
                gid: p.pw_gid,
                shell: copy_opt(p.pw_shell),
                homedir: copy_opt(p.pw_dir),
            });
        }
    }
}

/// The name of this machine.
pub fn hostname() -> Result<CString, i32> {
    // Darwin allows 256 bytes; the last byte stays the NUL that a cut name lacks.
    let mut name = [0u8; 257];
    // SAFETY: `name` is writable for the length that is given.
    if unsafe { gethostname(name.as_mut_ptr().cast(), name.len() - 1) } != 0 {
        return Err(last_errno());
    }
    Ok(until_nul(&name))
}

pub fn uv_os_getpid() -> i32 {
    std::process::id() as i32
}

pub fn uv_os_getppid() -> i32 {
    getppid()
}

// --- Environment ---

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

// --- Priority, Rusage, Title, Uname, Passwd, Interface Index ---

/// Query process scheduling priority (`PRIO_PROCESS`).
pub fn os_getpriority(pid: i32) -> Result<i32, i32> {
    clear_errno();
    let r = getpriority(0, pid as c_uint);
    if r == -1 {
        let e = raw_errno();
        if e != 0 {
            return Err(-e);
        }
    }
    Ok(r)
}

pub fn uv_os_setpriority(pid: i32, priority: i32) -> i32 {
    if !(-20..=19).contains(&priority) {
        return -EINVAL;
    }
    if setpriority(0, pid as c_uint, priority) != 0 {
        last_errno()
    } else {
        0
    }
}

fn rusage_of(who: c_int) -> Result<UvRusage, i32> {
    let mut s = SysRusage::default();
    // SAFETY: `s` is a valid, properly aligned writable `SysRusage`.
    if unsafe { libc_ext::getrusage(who, (&raw mut s).cast()) } != 0 {
        return Err(last_errno());
    }
    // macOS `getrusage` reports `ru_maxrss` in bytes; libuv normalizes to KiB.
    #[cfg(target_os = "macos")]
    let maxrss = (s.ru_maxrss as u64) / 1024;
    #[cfg(target_os = "linux")]
    let maxrss = s.ru_maxrss as u64;
    Ok(UvRusage {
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
    })
}

/// What this process has used.
pub fn rusage() -> Result<UvRusage, i32> {
    const RUSAGE_SELF: c_int = 0;
    rusage_of(RUSAGE_SELF)
}

/// Populate `out` with per-thread resource usage (matching `uv_getrusage_thread`).
/// What the calling thread has used.
pub fn thread_rusage() -> Result<UvRusage, i32> {
    #[cfg(target_os = "linux")]
    {
        rusage_of(1)
    }
    #[cfg(target_os = "macos")]
    {
        const THREAD_BASIC_INFO: c_uint = 3;
        #[repr(C)]
        #[derive(Default)]
        struct MachTimeValue {
            seconds: i32,
            microseconds: i32,
        }
        #[repr(C)]
        #[derive(Default)]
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
        let mut ti = ThreadBasicInfo::default();
        let mut count =
            (core::mem::size_of::<ThreadBasicInfo>() / core::mem::size_of::<u32>()) as c_uint;
        // SAFETY: `ti` matches `thread_basic_info_data_t`; `thread` is deallocated before return.
        let kr = unsafe {
            let thread = libc_ext::mach_thread_self();
            let kr =
                libc_ext::thread_info(thread, THREAD_BASIC_INFO, (&raw mut ti).cast(), &mut count);
            let _ = libc_ext::mach_port_deallocate(libc_ext::task_self_trap(), thread);
            kr
        };
        if kr != 0 {
            return Err(-EINVAL);
        }
        Ok(UvRusage {
            ru_utime: UvTimeval {
                tv_sec: c_long::from(ti.user_time.seconds),
                tv_usec: c_long::from(ti.user_time.microseconds),
            },
            ru_stime: UvTimeval {
                tv_sec: c_long::from(ti.system_time.seconds),
                tv_usec: c_long::from(ti.system_time.microseconds),
            },
            ..UvRusage::default()
        })
    }
}

/// The title of the process. libuv 1.52.1 gives none when `uv_setup_args` was never called, and Neovim never calls it.
pub fn process_title() -> Result<CString, i32> {
    Err(-ENOBUFS)
}

/// Gives the process a title: refused for the reason that [`process_title`] has none.
pub fn set_process_title(_title: &CStr) -> i32 {
    -ENOBUFS
}

/// The names of the system: sysname, release, version and machine.
pub fn uname() -> Result<[CString; 4], i32> {
    let mut u = Utsname::default();
    // SAFETY: `u` has the layout of `struct utsname`.
    if unsafe { libc_ext::uname((&raw mut u).cast()) } != 0 {
        return Err(last_errno());
    }
    // `uv_utsname_t` has 256 bytes for each, the NUL among them.
    Ok([
        &u.sysname[..],
        &u.release[..],
        &u.version[..],
        &u.machine[..],
    ]
    .map(|field| until_nul(&field[..field.len().min(255)])))
}

/// `getcwd(3)` into `buf`; gives the length. It fails with `ERANGE` as soon as the path does not fit.
pub fn getcwd(buf: &mut [u8]) -> Result<usize, i32> {
    // SAFETY: `buf` can be written for its whole length.
    if unsafe { libc_ext::getcwd(buf.as_mut_ptr().cast(), buf.len()) }.is_null() {
        return Err(last_errno());
    }
    Ok(buf.iter().position(|&b| b == 0).unwrap_or(buf.len()))
}

/// The name of the network interface with the number `ifindex`.
pub fn interface_name(ifindex: u32) -> Result<CString, i32> {
    let mut name = [0u8; 64];
    // SAFETY: `name` is larger than `IF_NAMESIZE` (16).
    if unsafe { if_indextoname(ifindex, name.as_mut_ptr().cast()) }.is_null() {
        return Err(-ENXIO);
    }
    Ok(until_nul(&name))
}

/// The bytes of a field that a system call filled, up to its NUL.
fn until_nul(field: &[u8]) -> CString {
    CString::new(field.split(|&b| b == 0).next().unwrap_or_default()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stateless_os_queries_succeed() {
        assert_eq!(uv_version(), 0x01_34_01);
        assert!(uv_hrtime() > 0);
        assert!(uv_get_total_memory() > 0);
        assert!(uv_available_parallelism() >= 1);
        assert!(uv_os_getpid() > 0);
        assert!(uv_os_getppid() > 0);

        let rss = resident_set_memory().unwrap();
        assert!(rss > 0);
        assert!(uptime().unwrap() > 0.0);
        assert!(load_average().iter().all(|load| *load >= 0.0));
        assert!(uname().unwrap().iter().all(|name| !name.is_empty()));
        assert!(!hostname().unwrap().is_empty());
        assert!(!current_passwd().unwrap().username.is_empty());
        assert_eq!(interface_name(u32::MAX), Err(-ENXIO));
        assert_eq!(process_title(), Err(-ENOBUFS));
        assert!(os_getpriority(0).is_ok());

        let used = rusage().unwrap();
        assert!(used.ru_maxrss > 0);
        #[cfg(target_os = "macos")]
        assert!(used.ru_maxrss < (rss as u64 / 1024).saturating_mul(64));
        let thread_used = thread_rusage().unwrap();
        #[cfg(target_os = "macos")]
        assert_eq!(thread_used.ru_maxrss, 0);
        #[cfg(target_os = "linux")]
        assert!(thread_used.ru_maxrss > 0);
    }

    #[test]
    fn a_field_ends_at_its_nul_or_at_its_end() {
        assert_eq!(until_nul(b"ab\0c").as_c_str(), c"ab");
        assert_eq!(until_nul(b"abc").as_c_str(), c"abc");
        assert_eq!(until_nul(b"").as_c_str(), c"");
    }
}
