//! Operating-system services shared by editor and script callers.

pub(crate) use super::backend::libuv::os::{
    DynamicLibrary, ThreadId, chdir, chdir_legacy, cwd_into, exepath_into, getenv_into,
    homedir_into, hrtime_ns, kill, mutex_destroy, mutex_init, mutex_lock, mutex_unlock, now_ms,
    random_into, realtime_ns, setenv, sleep_ms, total_memory, unsetenv, uptime_seconds,
    wall_clock_millis,
};

pub(crate) use super::backend::libuv::os::{
    AddrHints, AddrInfo, DnsRequest, InterfaceAddr, PasswdInfo, get_passwd, getaddrinfo_async,
    getaddrinfo_details, gethostname, getpid, interface_addresses, random,
};
#[cfg(unix)]
pub(crate) use super::backend::libuv::os::{getgid, getuid};
