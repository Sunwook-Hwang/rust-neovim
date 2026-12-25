//! Stateless `luv` OS, time, system-query, and process-identity bindings.
//!
//! Reuses `crate::runtime_rs::uv::os` wherever the underlying libuv call has
//! identical semantics, preserving C `luv`'s Lua return arity, table layouts,
//! and `(nil, "<NAME>: <desc>[: <src>]", "<NAME>")` error tuples.

use super::LuvStack;
use super::posix as libc;
use core::ffi::{CStr, c_int};
use std::ffi::{CString, OsStr};
use std::net::IpAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::runtime_rs::uv::{error::UvError, os};

#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;

/// Pure Safe Rust mapping from libuv handle type integer to `luv` handle name.
pub(crate) fn guess_handle_name(kind: i32) -> Option<&'static CStr> {
    match kind {
        1 => Some(c"async"),
        2 => Some(c"check"),
        3 => Some(c"fs_event"),
        4 => Some(c"fs_poll"),
        5 => Some(c"handle"),
        6 => Some(c"idle"),
        7 => Some(c"pipe"),
        8 => Some(c"poll"),
        9 => Some(c"prepare"),
        10 => Some(c"process"),
        11 => Some(c"stream"),
        12 => Some(c"tcp"),
        13 => Some(c"timer"),
        14 => Some(c"tty"),
        15 => Some(c"udp"),
        16 => Some(c"signal"),
        17 => Some(c"file"),
        _ => None,
    }
}

/// Pure Safe Rust validation for `uv.random` buffer length.
pub(crate) fn parse_random_buflen(buflen: isize) -> Option<usize> {
    if buflen < 0 || (buflen as usize) > 0x7FFF_FFFF {
        None
    } else {
        Some(buflen as usize)
    }
}

/// Pure Safe Rust IP family name for `uv.interface_addresses`.
pub(crate) fn ip_family_name(addr: IpAddr) -> &'static [u8] {
    match addr {
        IpAddr::V4(_) => b"inet",
        IpAddr::V6(_) => b"inet6",
    }
}

/// Pure Safe Rust lookup for `uv.os_getenv` preserving libuv's `EINVAL`/`ENOENT` semantics.
pub(crate) fn os_getenv_bytes(name_bytes: &[u8]) -> Result<Vec<u8>, c_int> {
    if name_bytes.is_empty() || name_bytes.contains(&0) {
        return Err(-libc::EINVAL);
    }
    #[cfg(unix)]
    let val = std::env::var_os(OsStr::from_bytes(name_bytes));
    #[cfg(not(unix))]
    let val = std::str::from_utf8(name_bytes)
        .ok()
        .and_then(std::env::var_os);
    match val {
        #[cfg(unix)]
        Some(v) => Ok(v.as_bytes().to_vec()),
        #[cfg(not(unix))]
        Some(v) => Ok(v.to_string_lossy().into_owned().into_bytes()),
        None => Err(-libc::ENOENT),
    }
}

/// Pure Safe Rust `(sec, usec)` split for `uv.gettimeofday`.
pub(crate) fn system_time_to_timeval(now: SystemTime) -> Result<(i64, i32), c_int> {
    match now.duration_since(UNIX_EPOCH) {
        Ok(dur) => Ok((dur.as_secs() as i64, dur.subsec_micros() as i32)),
        Err(err) => {
            let dur = err.duration();
            let secs = dur.as_secs() as i64;
            let micros = dur.subsec_micros() as i32;
            if micros == 0 {
                Ok((-secs, 0))
            } else {
                Ok((-secs - 1, 1_000_000 - micros))
            }
        }
    }
}

/// `uv.hrtime() -> number`
pub(super) fn luv_hrtime(s: LuvStack) -> i32 {
    s.push_number(os::hrtime_ns() as f64);
    1
}

/// `uv.sleep(msec)`
pub(super) fn luv_sleep(s: LuvStack) -> i32 {
    let ms = s.check_integer(1);
    os::sleep_ms(ms.max(0) as u32);
    0
}

/// `uv.uptime() -> number | (nil, err, name)`
pub(super) fn luv_uptime(s: LuvStack) -> i32 {
    match os::uptime_seconds() {
        Ok(secs) => {
            s.push_number(secs);
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.get_total_memory() -> number`
pub(super) fn luv_get_total_memory(s: LuvStack) -> i32 {
    s.push_number(os::total_memory() as f64);
    1
}

/// `uv.cwd() -> string | (nil, err, name)`
pub(super) fn luv_cwd(s: LuvStack) -> i32 {
    match os::cwd() {
        Ok(bytes) => {
            s.push_bytes(&bytes);
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.chdir(dir) -> true | (nil, err, name)`
pub(super) fn luv_chdir(s: LuvStack) -> i32 {
    let slice = s.check_lstring(1);
    let Ok(cpath) = CString::new(slice) else {
        return s.push_uv_error(-libc::EINVAL, None);
    };
    match os::chdir(&cpath) {
        Ok(()) => {
            s.push_bool(true);
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.exepath() -> string | (nil, err, name)`
pub(super) fn luv_exepath(s: LuvStack) -> i32 {
    match std::env::current_exe() {
        Ok(path) => {
            #[cfg(target_os = "macos")]
            let path = std::fs::canonicalize(&path).unwrap_or(path);
            #[cfg(unix)]
            s.push_bytes(path.as_os_str().as_bytes());
            #[cfg(not(unix))]
            s.push_bytes(path.to_string_lossy().as_bytes());
            1
        }
        Err(err) => {
            let err = err
                .raw_os_error()
                .map_or(UvError::INVALID, UvError::from_sys_error);
            s.push_uv_err(err, None)
        }
    }
}

/// `uv.os_homedir() -> string | (nil, err, name)`
pub(super) fn luv_os_homedir(s: LuvStack) -> i32 {
    match os::homedir() {
        Ok(bytes) => {
            s.push_bytes(&bytes);
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.os_tmpdir() -> string | (nil, err, name)`
pub(super) fn luv_os_tmpdir(s: LuvStack) -> i32 {
    match os::tmpdir() {
        Ok(bytes) => {
            s.push_bytes(&bytes);
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.os_gethostname() -> string | (nil, err, name)`
pub(super) fn luv_os_gethostname(s: LuvStack) -> i32 {
    match os::gethostname() {
        Ok(host) => {
            s.push_bytes(host.as_bytes());
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.os_getpid() -> integer` (also registered as `uv.getpid`)
pub(super) fn luv_os_getpid(s: LuvStack) -> i32 {
    s.push_integer(os::getpid() as isize);
    1
}

/// `uv.getuid() -> integer`
#[cfg(unix)]
pub(super) fn luv_getuid(s: LuvStack) -> i32 {
    s.push_integer(os::getuid() as isize);
    1
}

/// `uv.getgid() -> integer`
#[cfg(unix)]
pub(super) fn luv_getgid(s: LuvStack) -> i32 {
    s.push_integer(os::getgid() as isize);
    1
}

/// `uv.os_getenv(name, [size]) -> string | (nil, err, name)`
pub(super) fn luv_os_getenv(s: LuvStack) -> i32 {
    let name_bytes = s.check_lstring(1);
    if s.type_at(2) > 0 {
        let requested = s.check_integer(2);
        if requested < 0 {
            s.raise_error("Failed to allocate env buffer");
        }
        if requested == 0 {
            return s.push_uv_error(-libc::EINVAL, None);
        }
    }
    match os_getenv_bytes(name_bytes) {
        Ok(buf) => {
            s.push_bytes(&buf);
            1
        }
        Err(status) => s.push_uv_error(status, None),
    }
}

/// `uv.os_setenv(name, value) -> true | (nil, err, name)`
pub(super) fn luv_os_setenv(s: LuvStack) -> i32 {
    let nbytes = s.check_lstring(1);
    let vbytes = s.check_lstring(2);
    let (Ok(cname), Ok(cval)) = (CString::new(nbytes), CString::new(vbytes)) else {
        return s.push_uv_error(-libc::EINVAL, None);
    };
    // SAFETY: `cname` and `cval` are valid NUL-terminated C strings.
    let status = unsafe { os::setenv(cname.as_ptr().cast(), cval.as_ptr().cast()) };
    if status < 0 {
        return s.push_uv_error(status as c_int, None);
    }
    s.push_bool(true);
    1
}

pub(super) fn run_cstr_status_op<P>(s: LuvStack, op: unsafe fn(*const P) -> c_int) -> i32 {
    let bytes = s.check_lstring(1);
    let Ok(cstr) = CString::new(bytes) else {
        return s.push_uv_error(-libc::EINVAL, None);
    };
    // SAFETY: `cstr` is a valid NUL-terminated C string.
    let status = unsafe { op(cstr.as_ptr().cast()) };
    if status < 0 {
        return s.push_uv_error(status, None);
    }
    s.push_bool(true);
    1
}

/// `uv.os_unsetenv(name) -> true | (nil, err, name)`
pub(super) fn luv_os_unsetenv(s: LuvStack) -> i32 {
    run_cstr_status_op(s, crate::ffi::libuv::uv_os_unsetenv)
}

/// `uv.os_uname() -> table | (nil, err, name)`
pub(super) fn luv_os_uname(s: LuvStack) -> i32 {
    match os::uname() {
        Ok(info) => {
            s.create_table(0, 4);
            s.set_str_field(c"sysname", info.sysname.as_bytes());
            s.set_str_field(c"release", info.release.as_bytes());
            s.set_str_field(c"version", info.version.as_bytes());
            s.set_str_field(c"machine", info.machine.as_bytes());
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.os_get_passwd() -> table | (nil, err, name)`
pub(super) fn luv_os_get_passwd(s: LuvStack) -> i32 {
    match os::get_passwd() {
        Ok(info) => {
            s.create_table(0, 5);
            s.set_str_field(c"username", info.username.as_bytes());
            if let Some(uid) = info.uid {
                s.set_int_field(c"uid", uid as isize);
            }
            if let Some(gid) = info.gid {
                s.set_int_field(c"gid", gid as isize);
            }
            if let Some(shell) = info.shell {
                s.set_str_field(c"shell", shell.as_bytes());
            }
            if let Some(homedir) = info.homedir {
                s.set_str_field(c"homedir", homedir.as_bytes());
            }
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.cpu_info() -> table | (nil, err, name)`
pub(super) fn luv_cpu_info(s: LuvStack) -> i32 {
    match os::cpu_info() {
        Ok(cpus) => {
            s.create_table(cpus.len() as i32, 0);
            for (idx, cpu) in cpus.iter().enumerate() {
                s.create_table(0, 3);
                if let Some(ref model) = cpu.model {
                    s.set_str_field(c"model", model.as_bytes());
                }
                s.set_int_field(c"speed", cpu.speed as isize);
                s.create_table(0, 5);
                s.set_num_field(c"user", cpu.times.user as f64);
                s.set_num_field(c"nice", cpu.times.nice as f64);
                s.set_num_field(c"sys", cpu.times.sys as f64);
                s.set_num_field(c"idle", cpu.times.idle as f64);
                s.set_num_field(c"irq", cpu.times.irq as f64);
                s.set_field(-2, c"times");
                s.raw_seti(-2, (idx + 1) as i32);
            }
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.interface_addresses() -> table | (nil, err, name)`
pub(super) fn luv_interface_addresses(s: LuvStack) -> i32 {
    match os::interface_addresses() {
        Ok(entries) => {
            s.create_table(0, entries.len() as i32);
            for entry in entries {
                let name = entry.name.as_bytes();
                s.push_bytes(name);
                s.raw_get(-2);
                if s.type_at(-1) != 5 {
                    s.pop(1);
                    s.create_table(1, 0);
                    s.push_bytes(name);
                    s.push_value(-2);
                    s.raw_set(-4);
                }
                let next_idx = (s.obj_len(-1) + 1) as i32;
                s.create_table(0, 5);
                let ip_str = entry.address.to_string();
                let netmask_str = entry.netmask.to_string();
                s.set_str_field(c"ip", ip_str.as_bytes());
                s.set_str_field(c"netmask", netmask_str.as_bytes());
                s.set_str_field(c"family", ip_family_name(entry.address));
                s.set_str_field(c"mac", &entry.mac);
                s.set_bool_field(c"internal", entry.internal);
                s.raw_seti(-2, next_idx);
                s.pop(1);
            }
            1
        }
        Err(err) => s.push_uv_err(err, None),
    }
}

/// `uv.version() -> integer`
pub(super) fn luv_version(s: LuvStack) -> i32 {
    s.push_integer(crate::ffi::libuv::uv_version() as isize);
    1
}

/// Format a packed libuv version `(major << 16) | (minor << 8) | patch` as `"M.m.p"`.
pub(crate) fn format_uv_version(version: u32) -> String {
    format!(
        "{}.{}.{}",
        (version >> 16) & 0xff,
        (version >> 8) & 0xff,
        version & 0xff
    )
}

/// `uv.version_string() -> string`
pub(super) fn luv_version_string(s: LuvStack) -> i32 {
    let ver = format_uv_version(crate::ffi::libuv::uv_version());
    s.push_bytes(ver.as_bytes());
    1
}

/// `uv.loadavg() -> n1, n5, n15`
pub(super) fn luv_loadavg(s: LuvStack) -> i32 {
    let mut avg = [0.0f64; 3];
    // SAFETY: `avg` has 3 writable `f64` elements as required by `uv_loadavg`.
    unsafe { crate::ffi::libuv::uv_loadavg(avg.as_mut_ptr()) };
    s.push_number(avg[0]);
    s.push_number(avg[1]);
    s.push_number(avg[2]);
    3
}

/// `uv.get_free_memory() -> number`
pub(super) fn luv_get_free_memory(s: LuvStack) -> i32 {
    s.push_number(crate::ffi::libuv::uv_get_free_memory() as f64);
    1
}

/// `uv.get_constrained_memory() -> number`
pub(super) fn luv_get_constrained_memory(s: LuvStack) -> i32 {
    s.push_number(crate::ffi::libuv::uv_get_constrained_memory() as f64);
    1
}

/// `uv.get_available_memory() -> number`
pub(super) fn luv_get_available_memory(s: LuvStack) -> i32 {
    s.push_number(crate::ffi::libuv::uv_get_available_memory() as f64);
    1
}

/// `uv.resident_set_memory() -> number | (nil, err, name)`
pub(super) fn luv_resident_set_memory(s: LuvStack) -> i32 {
    let mut rss = 0usize;
    // SAFETY: `rss` is a valid writable `usize`.
    let status = unsafe { crate::ffi::libuv::uv_resident_set_memory(&mut rss) };
    if status < 0 {
        return s.push_uv_error(status, None);
    }
    s.push_number(rss as f64);
    1
}

/// `uv.os_getppid() -> integer`
pub(super) fn luv_os_getppid(s: LuvStack) -> i32 {
    s.push_integer(crate::ffi::libuv::uv_os_getppid() as isize);
    1
}

/// `uv.available_parallelism() -> integer`
pub(super) fn luv_available_parallelism(s: LuvStack) -> i32 {
    s.push_integer(crate::ffi::libuv::uv_available_parallelism() as isize);
    1
}

/// `uv.cpumask_size() -> integer | (nil, err, name)`
pub(super) fn luv_cpumask_size(s: LuvStack) -> i32 {
    let size = crate::runtime_rs::uv::native::thread::uv_cpumask_size();
    if size < 0 {
        return s.push_uv_error(size, None);
    }
    s.push_integer(size as isize);
    1
}

/// `uv.disable_stdio_inheritance()`
pub(super) fn luv_disable_stdio_inheritance(_s: LuvStack) -> i32 {
    crate::runtime_rs::uv::native::helpers::uv_disable_stdio_inheritance();
    0
}

/// `uv.guess_handle(fd) -> string?`
pub(super) fn luv_guess_handle(s: LuvStack) -> i32 {
    let fd = s.check_integer(1) as i32;
    let kind = crate::runtime_rs::uv::native::helpers::uv_guess_handle(fd);
    if let Some(name) = guess_handle_name(kind) {
        s.push_cstr(name);
        1
    } else {
        0
    }
}

/// `uv.get_process_title() -> string | (nil, err, name)`
pub(super) fn luv_get_process_title(s: LuvStack) -> i32 {
    let mut buf = [0u8; 512];
    // SAFETY: `buf` is writable for `buf.len()` bytes; on success `uv_get_process_title` NUL-terminates.
    let status =
        unsafe { crate::ffi::libuv::uv_get_process_title(buf.as_mut_ptr().cast(), buf.len()) };
    if status < 0 {
        return s.push_uv_error(status, None);
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    s.push_bytes(&buf[..len]);
    1
}

/// `uv.set_process_title(title) -> true | (nil, err, name)`
pub(super) fn luv_set_process_title(s: LuvStack) -> i32 {
    run_cstr_status_op(s, crate::ffi::libuv::uv_set_process_title)
}

/// `uv.os_getpriority(pid) -> integer | (nil, err, name)`
pub(super) fn luv_os_getpriority(s: LuvStack) -> i32 {
    let pid = s.check_integer(1) as i32;
    let mut prio = 0i32;
    // SAFETY: `prio` is a valid writable `i32`.
    let status = unsafe { crate::ffi::libuv::uv_os_getpriority(pid, &mut prio) };
    if status < 0 {
        return s.push_uv_error(status, None);
    }
    s.push_integer(prio as isize);
    1
}

/// `uv.os_setpriority(pid, priority) -> true | (nil, err, name)`
pub(super) fn luv_os_setpriority(s: LuvStack) -> i32 {
    let pid = s.check_integer(1) as i32;
    let prio = s.check_integer(2) as i32;
    let status = crate::ffi::libuv::uv_os_setpriority(pid, prio);
    if status < 0 {
        return s.push_uv_error(status, None);
    }
    s.push_bool(true);
    1
}

/// `uv.os_environ() -> table | (nil, err, name)`
pub(super) fn luv_os_environ(s: LuvStack) -> i32 {
    let pairs: Vec<(std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os().collect();
    s.create_table(0, pairs.len() as i32);
    for (k, v) in pairs {
        #[cfg(unix)]
        {
            s.push_bytes(k.as_bytes());
            s.push_bytes(v.as_bytes());
        }
        #[cfg(not(unix))]
        {
            s.push_bytes(k.to_string_lossy().as_bytes());
            s.push_bytes(v.to_string_lossy().as_bytes());
        }
        s.raw_set(-3);
    }
    1
}

fn if_index_query(
    s: LuvStack,
    op: unsafe fn(u32, *mut core::ffi::c_char, *mut usize) -> i32,
) -> i32 {
    let idx = s.check_integer(1) as u32;
    let mut buf = [0u8; 64];
    let mut size = buf.len();
    // SAFETY: `buf` is writable for `size` bytes; on success libuv writes `size` bytes.
    let status = unsafe { op(idx, buf.as_mut_ptr().cast(), &mut size) };
    if status < 0 {
        return s.push_uv_error(status, None);
    }
    s.push_bytes(&buf[..size.min(buf.len())]);
    1
}

/// `uv.if_indextoname(ifindex) -> string | (nil, err, name)`
pub(super) fn luv_if_indextoname(s: LuvStack) -> i32 {
    if_index_query(s, crate::ffi::libuv::uv_if_indextoname)
}

/// `uv.if_indextoiid(ifindex) -> string | (nil, err, name)`
pub(super) fn luv_if_indextoiid(s: LuvStack) -> i32 {
    if_index_query(s, crate::ffi::libuv::uv_if_indextoiid)
}

#[cfg(unix)]
fn set_posix_id<T>(s: LuvStack, id: T, op: unsafe extern "C" fn(T) -> c_int, err_msg: &str) -> i32 {
    // SAFETY: `op` (`setuid`/`setgid`) takes a scalar POSIX ID.
    let rc = unsafe { op(id) };
    if rc == -1 {
        s.raise_error(err_msg);
    }
    0
}

/// `uv.setgid(gid)`
#[cfg(unix)]
pub(super) fn luv_setgid(s: LuvStack) -> i32 {
    let gid = s.check_integer(1) as libc::gid_t;
    set_posix_id(s, gid, libc::setgid, "Error setting GID")
}

#[derive(Default)]
#[repr(C)]
struct UvTimeval {
    tv_sec: libc::c_long,
    tv_usec: libc::c_long,
}

#[derive(Default)]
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

fn push_rusage_table(s: LuvStack, r: &UvRusage) {
    s.create_table(0, 16);
    for (name, tv) in [(c"utime", &r.ru_utime), (c"stime", &r.ru_stime)] {
        s.create_table(0, 2);
        s.set_int_field(c"sec", tv.tv_sec as isize);
        s.set_int_field(c"usec", tv.tv_usec as isize);
        s.set_field(-2, name);
    }
    for (name, val) in [
        (c"maxrss", r.ru_maxrss),
        (c"ixrss", r.ru_ixrss),
        (c"idrss", r.ru_idrss),
        (c"isrss", r.ru_isrss),
        (c"minflt", r.ru_minflt),
        (c"majflt", r.ru_majflt),
        (c"nswap", r.ru_nswap),
        (c"inblock", r.ru_inblock),
        (c"oublock", r.ru_oublock),
        (c"msgsnd", r.ru_msgsnd),
        (c"msgrcv", r.ru_msgrcv),
        (c"nsignals", r.ru_nsignals),
        (c"nvcsw", r.ru_nvcsw),
        (c"nivcsw", r.ru_nivcsw),
    ] {
        s.set_int_field(name, val as isize);
    }
}

fn rusage_query(s: LuvStack, op: unsafe fn(*mut core::ffi::c_void) -> i32) -> i32 {
    let mut rusage = UvRusage::default();
    // SAFETY: `UvRusage` matches libuv's `uv_rusage_t` ABI and is initialized to zeroes.
    let ret = unsafe { op((&raw mut rusage).cast()) };
    if ret < 0 {
        return s.push_uv_error(ret, None);
    }
    push_rusage_table(s, &rusage);
    1
}

/// `uv.getrusage() -> table | (nil, err, name)`
pub(super) fn luv_getrusage(s: LuvStack) -> i32 {
    rusage_query(s, crate::ffi::libuv::uv_getrusage)
}

/// `uv.getrusage_thread() -> table | (nil, err, name)`
pub(super) fn luv_getrusage_thread(s: LuvStack) -> i32 {
    rusage_query(s, crate::ffi::libuv::uv_getrusage_thread)
}

/// `uv.gettimeofday() -> sec, usec | (nil, err, name)`
pub(super) fn luv_gettimeofday(s: LuvStack) -> i32 {
    match system_time_to_timeval(SystemTime::now()) {
        Ok((sec, usec)) => {
            s.push_integer(sec as isize);
            s.push_integer(usec as isize);
            2
        }
        Err(ret) => s.push_uv_error(ret, None),
    }
}

/// Pure Safe Rust domain enum for `uv.clock_gettime` clock identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum UvClockId {
    Monotonic = 0,
    Realtime = 1,
}

impl UvClockId {
    /// Parses a `luv` clock identifier name (`"monotonic"` or `"realtime"`).
    pub fn parse(name: &[u8]) -> Option<Self> {
        match name {
            b"monotonic" => Some(Self::Monotonic),
            b"realtime" => Some(Self::Realtime),
            _ => None,
        }
    }
}

/// Split signed epoch nanoseconds into `(sec, nsec)` with `0 <= nsec < 1_000_000_000`.
pub(crate) fn split_ns_to_sec_nsec(ns: i64) -> (i64, i32) {
    (
        ns.div_euclid(1_000_000_000),
        ns.rem_euclid(1_000_000_000) as i32,
    )
}

/// `uv.clock_gettime(clock_id) -> { sec, nsec } | (nil, err, name)`
pub(super) fn luv_clock_gettime(s: LuvStack) -> i32 {
    let Some(clock_id) = UvClockId::parse(s.check_lstring(1)) else {
        s.arg_error(1, c"invalid clock_id");
    };
    let (sec, nsec) = match clock_id {
        UvClockId::Monotonic => {
            let ns = os::hrtime_ns();
            ((ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i32)
        }
        UvClockId::Realtime => match os::realtime_ns() {
            Ok(ns) => split_ns_to_sec_nsec(ns),
            Err(err) => return s.push_uv_err(err, None),
        },
    };
    s.create_table(0, 2);
    s.set_int_field(c"sec", sec as isize);
    s.set_int_field(c"nsec", nsec as isize);
    1
}

unsafe extern "C" fn random_cb(
    raw_req: *mut core::ffi::c_void,
    status: i32,
    buf: *mut core::ffi::c_void,
    buflen: usize,
) {
    // SAFETY: `raw_req` was created by `req::alloc` in `luv_random`.
    unsafe {
        let data = super::req::data(raw_req);
        if data.is_null() {
            return;
        }
        let s = LuvStack::from_raw((*(*data).ctx).state);
        let nargs = if status < 0 {
            s.push_status(status);
            1
        } else {
            s.push_nil();
            let slice = if buflen == 0 || buf.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(buf.cast::<u8>(), buflen)
            };
            s.push_bytes(slice);
            2
        };
        super::req::fulfill(s, &*data, nargs);
        super::req::detach(raw_req);
        super::req::cleanup(s, data);
    }
}

/// `uv.random(buflen [, flags [, callback]]) -> string | integer | (nil, err, name)`
pub(super) fn luv_random(s: LuvStack) -> i32 {
    let Some(buflen) = parse_random_buflen(s.check_integer(1)) else {
        return s.push_uv_error(-libc::E2BIG, None);
    };
    let flags = match s.type_at(2) {
        t if t <= 0 => 0u32,
        3 => s.to_integer(2) as u32,
        5 => 0u32,
        _ => s.arg_error(2, c"expected nil, integer, or table"),
    };
    let cb_ref = super::req::continuation(s, 3);
    if cb_ref == super::NOREF {
        if flags != 0 {
            return s.push_uv_error(-libc::EINVAL, None);
        }
        return match os::random(buflen) {
            Ok(bytes) => {
                s.push_bytes(&bytes);
                1
            }
            Err(err) => s.push_uv_err(err, None),
        };
    }
    let buf = s.inner().new_userdata(buflen.max(1));
    // SAFETY: `buf` is a freshly allocated Lua userdata of at least `buflen` bytes rooted on stack;
    // async requests root `buf` and `raw_req` via `req::root_data`.
    unsafe {
        let ctx = super::context(s);
        let buf_idx = s.get_top();
        let raw_req = super::req::alloc(s, super::ReqKind::Random, cb_ref);
        super::req::root_data(s, &mut *super::req::data(raw_req), buf_idx);
        let ret = crate::ffi::libuv::uv_random(
            (*ctx).loop_,
            raw_req,
            buf,
            buflen,
            flags,
            random_cb as *mut core::ffi::c_void,
        );
        if ret < 0 {
            return super::req::finish_submit(s, raw_req, ret);
        }
        s.push_result(ret)
    }
}

/// `uv.setuid(uid)`
#[cfg(unix)]
pub(super) fn luv_setuid(s: LuvStack) -> i32 {
    let uid = s.check_integer(1) as libc::uid_t;
    set_posix_id(s, uid, libc::setuid, "Error setting UID")
}

#[cfg(test)]
mod misc_safe_tests {
    use super::{
        UvClockId, format_uv_version, guess_handle_name, ip_family_name, os_getenv_bytes,
        parse_random_buflen, split_ns_to_sec_nsec, system_time_to_timeval,
    };
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn os_getenv_bytes_and_timeval_conversion() {
        assert!(os_getenv_bytes(b"").is_err());
        assert!(os_getenv_bytes(b"FOO\0BAR").is_err());
        assert!(os_getenv_bytes(b"RVIM_DEFINITELY_UNSET_VAR_D82").is_err());
        assert_eq!(
            system_time_to_timeval(UNIX_EPOCH + Duration::new(123, 456_789_000)),
            Ok((123, 456_789))
        );
        assert_eq!(
            system_time_to_timeval(UNIX_EPOCH - Duration::new(1, 250_000_000)),
            Ok((-2, 750_000))
        );
    }

    #[test]
    fn uv_clock_id_parses_known_clocks() {
        assert_eq!(UvClockId::parse(b"monotonic"), Some(UvClockId::Monotonic));
        assert_eq!(UvClockId::parse(b"realtime"), Some(UvClockId::Realtime));
        assert_eq!(UvClockId::Monotonic as i32, 0);
        assert_eq!(UvClockId::Realtime as i32, 1);
        assert_eq!(UvClockId::parse(b"boottime"), None);
        assert_eq!(UvClockId::parse(b""), None);
    }

    #[test]
    fn guess_handle_name_maps_all_known_kinds() {
        assert_eq!(guess_handle_name(1), Some(c"async"));
        assert_eq!(guess_handle_name(7), Some(c"pipe"));
        assert_eq!(guess_handle_name(12), Some(c"tcp"));
        assert_eq!(guess_handle_name(14), Some(c"tty"));
        assert_eq!(guess_handle_name(17), Some(c"file"));
        assert_eq!(guess_handle_name(0), None);
        assert_eq!(guess_handle_name(18), None);
        assert_eq!(guess_handle_name(-1), None);
    }

    #[test]
    fn parse_random_buflen_bounds() {
        assert_eq!(parse_random_buflen(0), Some(0));
        assert_eq!(parse_random_buflen(32), Some(32));
        assert_eq!(parse_random_buflen(0x7FFF_FFFF), Some(0x7FFF_FFFF));
        assert_eq!(parse_random_buflen(-1), None);
        assert_eq!(parse_random_buflen(0x8000_0000), None);
    }

    #[test]
    fn ip_family_name_distinguishes_v4_and_v6() {
        assert_eq!(ip_family_name(IpAddr::V4(Ipv4Addr::LOCALHOST)), b"inet");
        assert_eq!(ip_family_name(IpAddr::V6(Ipv6Addr::LOCALHOST)), b"inet6");
    }

    #[test]
    fn split_ns_to_sec_nsec_handles_positive_zero_and_negative_epochs() {
        assert_eq!(split_ns_to_sec_nsec(0), (0, 0));
        assert_eq!(split_ns_to_sec_nsec(1_234_567_890), (1, 234_567_890));
        assert_eq!(split_ns_to_sec_nsec(-1), (-1, 999_999_999));
        assert_eq!(split_ns_to_sec_nsec(-1_000_000_000), (-1, 0));
        assert_eq!(split_ns_to_sec_nsec(-1_250_000_000), (-2, 750_000_000));
    }

    #[test]
    fn format_uv_version_matches_packed_semver() {
        assert_eq!(format_uv_version(0x01_34_01), "1.52.1");
        assert_eq!(format_uv_version(0x01_33_00), "1.51.0");
        assert_eq!(format_uv_version(0x00_00_00), "0.0.0");
        assert_eq!(format_uv_version(crate::ffi::libuv::uv_version()), "1.52.1");
    }
}
