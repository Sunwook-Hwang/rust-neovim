//! Operating-system services shared by editor and script callers.

pub(crate) use super::backend::libuv::os::{
    DynamicLibrary, ThreadId, chdir, chdir_legacy, cwd_into, exepath_into, getenv_into,
    homedir_into, hrtime_ns, kill, mutex_destroy, mutex_init, mutex_lock, mutex_unlock, now_ms,
    random_into, realtime_ns, setenv, sleep_ms, total_memory, unsetenv, uptime_seconds,
    wall_clock_millis,
};

pub(crate) use super::backend::libuv::os::{
    AddrHints, AddrInfo, DnsRequest, InterfaceAddr, PasswdInfo, cpu_info, cwd, get_passwd,
    getaddrinfo_async, getaddrinfo_details, gethostname, getpid, homedir, interface_addresses,
    random, tmpdir, uname,
};
#[cfg(unix)]
pub(crate) use super::backend::libuv::os::{getgid, getuid};

/// Signal names supported by luv, in native signal-number order.
pub(crate) fn named_signal(name: &str) -> Option<i32> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let names = [
        "", "hup", "int", "quit", "ill", "trap", "abrt", "bus", "fpe", "kill", "usr1", "segv",
        "usr2", "pipe", "alrm", "term", "stkflt", "chld", "cont", "stop", "tstp", "ttin", "ttou",
        "urg", "xcpu", "xfsz", "vtalrm", "prof", "winch", "io", "pwr", "sys",
    ];
    #[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
    let names = [
        "", "hup", "int", "quit", "ill", "trap", "abrt", "", "fpe", "kill", "bus", "segv", "sys",
        "pipe", "alrm", "term", "urg", "stop", "tstp", "cont", "chld", "ttin", "ttou", "io",
        "xcpu", "xfsz", "vtalrm", "prof", "winch", "", "usr1", "usr2",
    ];
    #[cfg(windows)]
    let names = [
        "", "hup", "int", "quit", "ill", "", "", "", "fpe", "kill", "", "segv", "", "", "", "term",
        "", "", "", "", "", "break", "abrt", "", "", "", "", "", "winch",
    ];
    let name = name.split('\0').next()?.to_ascii_lowercase();
    let name = name.strip_prefix("sig")?;
    #[cfg(unix)]
    if name == "iot" {
        return Some(6);
    }
    names
        .iter()
        .position(|signal| !signal.is_empty() && *signal == name)
        .map(|number| number as i32)
}
