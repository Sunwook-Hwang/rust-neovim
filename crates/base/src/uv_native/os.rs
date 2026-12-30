//! Pure Rust stateless OS, time, memory, environment, and system-query primitives
//! replacing `libuv` OS functions.

use crate::cstr_arg::CStrArg;
use core::ffi::{CStr, c_char, c_int, c_long, c_uint, c_void};
use core::ptr;
use std::borrow::Cow;
use std::ffi::CString;
use std::sync::OnceLock;
use std::time::Duration;

#[cfg(target_os = "linux")]
use crate::ffi::libc_ext::Timespec;
use crate::ffi::libc_ext::{
    self, HOSTNAME_CAP, HostnameBuf, IfNameBuf, LOAD_AVG_THREE, SysRusage, Timeval, Utsname,
};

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
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    libc_ext::errno_cell().set(0);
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
use crate::ffi::libc_ext::{
    HOST_VM_INFO64, MIB_LEN_2, NULL_PTR, OwnedMachThreadPort, SysctlTimevalLen, SysctlTimevalMib,
    SysctlU64Len, SysctlU64Mib, TASK_BASIC_INFO_64, THREAD_BASIC_INFO, TaskBasicInfo64,
    TaskBasicInfo64Count, ThreadBasicInfo, ThreadBasicInfoCount, VmStat64, VmStat64Count, ZERO_LEN,
    clock_gettime_nsec_np, host_vm_info64, mach_host_self, sysctl_timeval, sysctl_u64,
    task_basic_info64, task_self_trap, thread_basic_info,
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
        let _ = libc_ext::clock_gettime(CLOCK_MONOTONIC, &mut ts);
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
        let mut info: u64 = 0;
        let mut size = SysctlU64Len::new();
        let rc = sysctl_u64(
            &SysctlU64Mib::HW_MEMSIZE,
            MIB_LEN_2,
            &mut info,
            &mut size,
            NULL_PTR,
            ZERO_LEN,
        );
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

/// The free pages of macOS, and the inactive ones when `inactive` is set, in bytes.
#[cfg(target_os = "macos")]
fn unused_pages(inactive: bool) -> u64 {
    const SC_PAGESIZE: c_int = 29;
    let mut stat = VmStat64::default();
    let mut count = VmStat64Count::new();
    if host_vm_info64(mach_host_self(), HOST_VM_INFO64, &mut stat, &mut count) != 0 {
        return 0;
    }
    let pages = u64::from(stat.free_count)
        + if inactive {
            u64::from(stat.inactive_count)
        } else {
            0
        };
    pages.saturating_mul(sysconf(SC_PAGESIZE).max(0) as u64)
}

pub fn uv_get_free_memory() -> u64 {
    #[cfg(target_os = "macos")]
    {
        unused_pages(false)
    }
    // libuv counts what the system can take back from its caches as free.
    #[cfg(target_os = "linux")]
    {
        const SC_PAGESIZE: c_int = 30;
        const SC_AVPHYS_PAGES: c_int = 86;
        let meminfo = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let line = meminfo
            .lines()
            .find_map(|line| line.strip_prefix("MemAvailable:"));
        match line.map_or(0, cgroup::number) {
            0 => {
                let (pages, size) = (sysconf(SC_AVPHYS_PAGES).max(0), sysconf(SC_PAGESIZE).max(0));
                (pages as u64).saturating_mul(size as u64)
            }
            kib => kib.saturating_mul(1024),
        }
    }
}

/// The limits that the memory control group of this process has, read as libuv does.
#[cfg(any(target_os = "linux", test))]
mod cgroup {
    /// The files with the soft limit, the hard limit and the use.
    const V1: [&str; 3] = [
        "memory.soft_limit_in_bytes",
        "memory.limit_in_bytes",
        "memory.usage_in_bytes",
    ];
    const V2: [&str; 3] = ["memory.high", "memory.max", "memory.current"];

    /// The number `text` starts with, `u64::MAX` for "max" and 0 for anything else.
    pub(super) fn number(text: &str) -> u64 {
        if text == "max\n" {
            return u64::MAX;
        }
        let text = text.trim_start();
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        text[..digits].parse().unwrap_or(0)
    }

    /// The limit and the use of the group that `own`, the text of /proc/self/cgroup, names. `read`
    /// gives the number in a file, 0 when there is none. A limit of 0 is not known, `u64::MAX` is none.
    pub(super) fn limit_and_use(
        own: &str,
        page_size: u64,
        read: impl Fn(&str) -> u64,
    ) -> (u64, u64) {
        const ROOT: &str = "/sys/fs/cgroup";
        let [high, max, used] = if let Some(group) = own.strip_prefix("0::/") {
            let group = group.lines().next().unwrap_or("");
            V2.map(|file| read(&format!("{ROOT}/{group}/{file}")))
        } else {
            let controller = own.lines().find_map(|line| line.split_once(":memory:/"));
            let in_group = controller.map_or([0; 3], |(_, group)| {
                V1.map(|file| read(&format!("{ROOT}/memory/{group}/{file}")))
            });
            let global = || V1.map(|file| read(&format!("{ROOT}/memory/{file}")));
            let [high, max, used] = if in_group[0] != 0 && in_group[1] != 0 {
                in_group
            } else {
                global()
            };
            let unlimited = i64::MAX as u64 & !(page_size - 1);
            let limit = |value| if value == unlimited { u64::MAX } else { value };
            [limit(high), limit(max), used]
        };
        (high.min(max), used)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn of_this_process() -> (u64, u64) {
        const SC_PAGESIZE: core::ffi::c_int = 30;
        let Ok(own) = std::fs::read_to_string("/proc/self/cgroup") else {
            return (0, 0);
        };
        let page_size = super::sysconf(SC_PAGESIZE).max(1) as u64;
        limit_and_use(&own, page_size, |file| {
            std::fs::read_to_string(file).map_or(0, |text| number(&text))
        })
    }
}

/// The memory limit of the process: 0 when it is not known, `u64::MAX` when there is none.
pub fn uv_get_constrained_memory() -> u64 {
    #[cfg(target_os = "linux")]
    {
        cgroup::of_this_process().0
    }
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}

pub fn uv_get_available_memory() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let (limit, used) = cgroup::of_this_process();
        if limit == 0 || limit > uv_get_total_memory() {
            return uv_get_free_memory();
        }
        limit.saturating_sub(used)
    }
    #[cfg(target_os = "macos")]
    {
        unused_pages(true)
    }
}

/// Query the current process's resident set size in bytes.
pub fn resident_set_memory() -> Result<usize, i32> {
    #[cfg(target_os = "macos")]
    {
        // libuv 1.52.1 (pinned by 0.12.6): `task_info(TASK_BASIC_INFO)` and its `resident_size`.
        let mut info = TaskBasicInfo64::default();
        let mut count = TaskBasicInfo64Count::new();
        let kr = task_basic_info64(task_self_trap(), TASK_BASIC_INFO_64, &mut info, &mut count);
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
        let mut boottime = Timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
        let mut size = SysctlTimevalLen::new();
        if sysctl_timeval(
            &SysctlTimevalMib::KERN_BOOTTIME,
            MIB_LEN_2,
            &mut boottime,
            &mut size,
            NULL_PTR,
            ZERO_LEN,
        ) != 0
        {
            return Err(last_errno());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| -EINVAL)?;
        let diff = (now.as_secs() as i64 - boottime.tv_sec) as f64
            + (i64::from(now.subsec_micros()) - i64::from(boottime.tv_usec)) as f64 / 1_000_000.0;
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
    if getloadavg(&mut avg, LOAD_AVG_THREE) == 3 {
        avg
    } else {
        [0.0; 3]
    }
}

pub fn uv_available_parallelism() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32)
}

/// The account of the user, as the password database gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasswdRecord {
    pub username: CString,
    pub uid: u32,
    pub gid: u32,
    pub shell: Option<CString>,
    pub homedir: Option<CString>,
}

/// How an account is asked for.
#[derive(Clone, Copy)]
pub(crate) enum Account<'a> {
    Number(u32),
    Name(&'a CStr),
}

/// What `read` makes of an account in the password database. The error is negative, `ENOENT` when there is none.
pub(crate) fn account<T>(
    which: Account<'_>,
    read: impl FnOnce(&libc_ext::Passwd<'_>) -> T,
) -> Result<T, i32> {
    use libc_ext::{PASSWD_TEXT_LEN, Passwd, PasswdText, getpwnam_r, getpwuid_r};
    let text: Box<[u8]> = vec![0; size_of::<PasswdText>()].into();
    let mut text: Box<PasswdText> = text.try_into().map_err(|_| -EINVAL)?;
    let mut account = Passwd::default();
    let mut found = None;
    let code = match which {
        Account::Number(uid) => {
            getpwuid_r(uid, &mut account, &mut text, PASSWD_TEXT_LEN, &mut found)
        }
        Account::Name(name) => getpwnam_r(
            name.into(),
            &mut account,
            &mut text,
            PASSWD_TEXT_LEN,
            &mut found,
        ),
    };
    if code != 0 {
        return Err(-code);
    }
    found.map(read).ok_or(-ENOENT)
}

static CURRENT_PASSWD: OnceLock<(u32, PasswdRecord)> = OnceLock::new();

fn lookup_passwd_by_uid(uid: u32) -> Result<PasswdRecord, i32> {
    account(Account::Number(uid), |account| {
        let owned = |text: CStrArg<'_>| text.text().to_owned();
        Some(PasswdRecord {
            username: account.name.map(owned)?,
            uid: account.uid,
            gid: account.gid,
            shell: account.shell.map(owned),
            homedir: account.dir.map(owned),
        })
    })?
    .ok_or(-ENOENT)
}

/// Pure helper: returns cached value for `uid` when already populated, otherwise calls `lookup`
/// and caches ONLY a successful answer so transient directory-service failures retry next time.
fn cached_or_lookup<T: Clone, E>(
    cell: &OnceLock<(u32, T)>,
    uid: u32,
    lookup: impl FnOnce(u32) -> Result<T, E>,
) -> Result<T, E> {
    if let Some((cached_uid, record)) = cell.get()
        && *cached_uid == uid
    {
        return Ok(record.clone());
    }
    let record = lookup(uid)?;
    let _ = cell.set((uid, record.clone()));
    Ok(record)
}

/// Returns the username for `uid`, reusing the per-process cache for the current process's UID.
/// Only successful lookups are cached; errors are not cached so the next caller retries.
pub(crate) fn lookup_username_for_uid(uid: u32) -> Option<Cow<'static, CStr>> {
    if let Some((cached_uid, record)) = CURRENT_PASSWD.get()
        && *cached_uid == uid
    {
        return Some(Cow::Borrowed(record.username.as_c_str()));
    }
    if uid == libc_ext::getuid() {
        let record = lookup_passwd_by_uid(uid).ok()?;
        let _ = CURRENT_PASSWD.set((uid, record.clone()));
        if let Some((cached_uid, cached)) = CURRENT_PASSWD.get()
            && *cached_uid == uid
        {
            return Some(Cow::Borrowed(cached.username.as_c_str()));
        }
        return Some(Cow::Owned(record.username));
    }
    account(Account::Number(uid), |it| {
        it.name.map(|name| name.text().to_owned())
    })
    .ok()
    .flatten()
    .map(Cow::Owned)
}

/// The account of the user that runs the editor, cached per process after the first success.
pub fn current_passwd() -> Result<PasswdRecord, i32> {
    cached_or_lookup(&CURRENT_PASSWD, libc_ext::getuid(), lookup_passwd_by_uid)
}

/// The name of this machine.
pub fn hostname() -> Result<CString, i32> {
    // Darwin allows 256 bytes; the last byte stays the NUL that a cut name lacks.
    let mut name = HostnameBuf([0u8; 257]);
    if gethostname(&mut name, HOSTNAME_CAP) != 0 {
        return Err(last_errno());
    }
    Ok(until_nul(&name.0))
}

pub fn uv_os_getpid() -> i32 {
    std::process::id() as i32
}

pub fn uv_os_getppid() -> i32 {
    getppid()
}

// --- Environment ---

/// Sets environment variable `name` to `value` on the editor's main thread.
pub fn uv_os_setenv(name: &CStr, value: &CStr) -> i32 {
    // SAFETY: `name` and `value` are NUL-terminated C strings on the main thread.
    unsafe {
        if setenv(name.as_ptr(), value.as_ptr(), 1) != 0 {
            last_errno()
        } else {
            0
        }
    }
}

/// Removes environment variable `name` on the editor's main thread.
pub fn uv_os_unsetenv(name: &CStr) -> i32 {
    // SAFETY: `name` is a NUL-terminated C string on the main thread.
    unsafe {
        if unsetenv(name.as_ptr()) != 0 {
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
    if libc_ext::getrusage(who, &mut s) != 0 {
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
        let thread = OwnedMachThreadPort::current();
        let mut ti = ThreadBasicInfo::default();
        let mut count = ThreadBasicInfoCount::new();
        let kr = thread_basic_info(thread.raw(), THREAD_BASIC_INFO, &mut ti, &mut count);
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
    if libc_ext::uname(&mut u) != 0 {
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
/// `std::env::current_dir()` does without the limit: it asks again with a longer buffer, which takes
/// macOS seconds for a very long path.
pub fn getcwd(buf: &mut [u8]) -> Result<usize, i32> {
    // SAFETY: `buf` can be written for its whole length.
    if unsafe { libc_ext::getcwd(buf.as_mut_ptr().cast(), buf.len()) }.is_null() {
        return Err(last_errno());
    }
    Ok(buf.iter().position(|&b| b == 0).unwrap_or(buf.len()))
}

/// The name of the network interface with the number `ifindex`.
pub fn interface_name(ifindex: u32) -> Result<CString, i32> {
    let mut name = IfNameBuf([0u8; 64]);
    if if_indextoname(ifindex, &mut name).is_null() {
        return Err(-ENXIO);
    }
    Ok(until_nul(&name.0))
}

/// The bytes of a field that a system call filled, up to its NUL.
fn until_nul(field: &[u8]) -> CString {
    CString::new(field.split(|&b| b == 0).next().unwrap_or_default()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_of_a_memory_control_group() {
        const NONE: u64 = i64::MAX as u64 & !4095;
        let limits = |own, files: &[(&str, &str)]| {
            cgroup::limit_and_use(own, 4096, |path| {
                let path = path.strip_prefix("/sys/fs/cgroup/").unwrap();
                let file = files.iter().find(|(name, _)| *name == path);
                file.map_or(0, |(_, text)| cgroup::number(text))
            })
        };
        let v2 = [
            ("a/b/memory.max", "4096\n"),
            ("a/b/memory.high", "max\n"),
            ("a/b/memory.current", "17\n"),
        ];
        assert_eq!(limits("0::/a/b\n", &v2), (4096, 17));
        assert_eq!(limits("0::/\n", &v2), (0, 0));
        let root = [("/memory.max", "max\n"), ("/memory.high", "max\n")];
        assert_eq!(limits("0::/\n", &root), (u64::MAX, 0));

        let own = "12:cpu:/x\n5:memory:/docker/1\n0::/y\n";
        let none = NONE.to_string();
        let global = [
            ("memory/memory.soft_limit_in_bytes", none.as_str()),
            ("memory/memory.limit_in_bytes", "8192\n"),
            ("memory/memory.usage_in_bytes", "5\n"),
            ("memory/docker/1/memory.soft_limit_in_bytes", none.as_str()),
        ];
        assert_eq!(limits(own, &global), (8192, 5));
        assert_eq!(limits("1:cpu:/\n", &global), (8192, 5));
        let group = [
            global[3],
            ("memory/docker/1/memory.limit_in_bytes", none.as_str()),
        ];
        assert_eq!(limits(own, &group), (u64::MAX, 0));
    }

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
        let user = current_passwd().unwrap();
        assert!(!user.username.is_empty());
        assert_eq!(current_passwd().unwrap(), user);
        assert_eq!(
            lookup_username_for_uid(user.uid).as_deref(),
            Some(user.username.as_c_str())
        );

        // Errors must not be cached; subsequent caller retries and caches once it succeeds.
        let cell: OnceLock<(u32, &'static str)> = OnceLock::new();
        let mut attempts = 0;
        assert_eq!(
            cached_or_lookup(&cell, 501, |_| {
                attempts += 1;
                Err(-ENOENT)
            }),
            Err(-ENOENT)
        );
        assert_eq!(attempts, 1);
        assert_eq!(
            cached_or_lookup(&cell, 501, |_| {
                attempts += 1;
                Ok::<_, i32>("alice")
            }),
            Ok("alice")
        );
        assert_eq!(attempts, 2);
        // Cached hit for same UID does not invoke lookup again.
        assert_eq!(
            cached_or_lookup(&cell, 501, |_| {
                attempts += 1;
                Ok::<_, i32>("should-not-run")
            }),
            Ok("alice")
        );
        assert_eq!(attempts, 2);
        // Different UID bypasses cache.
        assert_eq!(
            cached_or_lookup(&cell, 502, |_| {
                attempts += 1;
                Ok::<_, i32>("bob")
            }),
            Ok("bob")
        );
        assert_eq!(attempts, 3);
        let by_name = account(Account::Name(&user.username), |it| (it.uid, it.gid));
        assert_eq!(by_name, Ok((user.uid, user.gid)));
        assert!(account(Account::Name(c"nobody has this name"), |_| ()).is_err());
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
