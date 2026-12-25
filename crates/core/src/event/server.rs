//! RPC server lifecycle and address-list ownership.
use super::{channel, socket, socket_host};
use crate::runtime_rs::uv::legacy;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    environment::{
        access::{env_exists, getenv_bytes, os_unsetenv},
        identity::os_get_pid,
        stdpaths,
    },
};
use core::{ffi::c_void, mem, ptr};
use std::ffi::{CStr, CString};
const WATCHER_SIZE: usize = 576;
pub(crate) const WINDOWS: bool = cfg!(windows);
pub type Host = u8;

struct RegisteredServer {
    watcher: *mut c_void,
    addr: CString,
}

/// Safe Rust registry of active RPC server watchers and address sequence counter,
/// replacing the C-ported `REOVIM_SERVER_WATCHERS` `GArray` and `REOVIM_SERVER_COUNT` global.
#[derive(Default)]
struct ServerRegistry {
    watchers: Vec<RegisteredServer>,
    count: u32,
}

impl ServerRegistry {
    fn next_count(&mut self) -> u32 {
        let current = self.count;
        self.count = current.wrapping_add(1);
        current
    }

    fn first_addr(&self) -> Option<&CStr> {
        self.watchers.first().map(|s| s.addr.as_c_str())
    }

    fn push(&mut self, watcher: *mut c_void, addr: CString) {
        self.watchers.push(RegisteredServer { watcher, addr });
    }

    fn swap_remove(&mut self, idx: usize) -> *mut c_void {
        self.watchers.swap_remove(idx).watcher
    }

    fn snapshot(&self) -> Vec<*mut c_void> {
        self.watchers.iter().map(|s| s.watcher).collect()
    }

    fn take_all(&mut self) -> Vec<*mut c_void> {
        core::mem::take(&mut self.watchers)
            .into_iter()
            .map(|s| s.watcher)
            .collect()
    }
}

thread_local! {
    static SERVERS: core::cell::RefCell<ServerRegistry> =
        core::cell::RefCell::new(ServerRegistry::default());
}

#[inline(always)]
fn address_ptr(w: *mut c_void) -> *const u8 {
    w.cast::<u8>().wrapping_add(socket_host::ADDRESS)
}
fn set_primary() {
    let first = SERVERS.with(|s| s.borrow().first_addr().map(ToOwned::to_owned));
    super::libuv_proc::retired::reovim_server_primary_set(first.as_deref());
}
unsafe extern "C" fn free_native(w: *mut c_void, _data: *mut c_void) {
    // SAFETY: Invoked by `socket_watcher_close` when heap-allocated `SocketWatcher` `w` is ready to be freed.
    unsafe {
        reovim_xfree(w);
    }
}
fn teardown() {
    let watchers = SERVERS.with(|s| s.borrow_mut().take_all());
    for w in watchers {
        // SAFETY: Called once during main-thread shutdown with exclusive ownership of registered server watchers.
        unsafe { socket::reovim_event_socket_socket_watcher_close(w, Some(free_native)) };
    }
}
// snprintf-style truncation counts all bytes while storing at most capacity-1.
fn append(out: &mut [u8; 256], used: &mut usize, bytes: &[u8]) {
    for &b in bytes {
        if *used < out.len() - 1 {
            out[*used] = b;
        }
        *used += 1;
    }
}
fn decimal(out: &mut [u8; 256], used: &mut usize, mut n: u64) {
    let mut buf = [0; 20];
    let mut pos = 20;
    loop {
        pos -= 1;
        buf[pos] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    append(out, used, &buf[pos..]);
}
fn is_server_name_only(endpoint: &[u8]) -> bool {
    !endpoint.iter().any(|&b| matches!(b, b':' | b'/' | b'\\'))
}
fn format_server_address(
    dir: Option<&[u8]>,
    name: &[u8],
    pid: u64,
    count: u32,
    windows: bool,
) -> ([u8; 256], usize) {
    let mut out = [0u8; 256];
    let mut used = 0;
    if windows {
        append(&mut out, &mut used, b"\\\\.\\pipe\\");
    } else {
        if let Some(d) = dir {
            append(&mut out, &mut used, d);
        }
        append(&mut out, &mut used, b"/");
    }
    append(&mut out, &mut used, name);
    append(&mut out, &mut used, b".");
    decimal(&mut out, &mut used, pid);
    append(&mut out, &mut used, b".");
    decimal(&mut out, &mut used, u64::from(count));
    (out, used)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerInitSource {
    CliArg,
    EnvVar,
    Generated,
}

impl ServerInitSource {
    const fn is_start_ok(self, status: i32) -> bool {
        status == 0 || matches!(self, Self::Generated)
    }

    const fn is_cli_arg(self) -> bool {
        matches!(self, Self::CliArg)
    }
}

fn generate_address(name: Option<&[u8]>) -> [u8; 256] {
    let count = SERVERS.with(|s| s.borrow_mut().next_count());
    let dir = (!WINDOWS).then(|| stdpaths::stdpaths_get_xdg_var_bytes(4).unwrap_or_default());
    let default_name = name.is_none().then(|| stdpaths::appname_bytes(true));
    let name_slice = name.unwrap_or_else(|| default_name.as_deref().unwrap_or(b"rvim"));
    let (out, used) = format_server_address(
        dir.as_deref(),
        name_slice,
        os_get_pid() as u64,
        count,
        WINDOWS,
    );
    if used >= out.len() {
        let truncated = CStr::from_bytes_until_nul(&out)
            .map(CStr::to_bytes)
            .unwrap_or(&out);
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::TruncatedAddress(truncated),
        );
    }
    out
}
fn new_address(name: Option<&CStr>) -> *mut u8 {
    let out = generate_address(name.map(CStr::to_bytes));
    // SAFETY: `generate_address` always produces a NUL-terminated `[u8; 256]`.
    unsafe { reovim_xstrdup(out.as_ptr()) }
}
fn owns(endpoint: Option<&CStr>) -> bool {
    let Some(endpoint) = endpoint else {
        return false;
    };
    let watchers = SERVERS.with(|s| s.borrow().snapshot());
    // SAFETY: `endpoint` and each registered watcher's address buffer are valid NUL-terminated
    // strings; `entry_fix_fname` returns a heap-allocated NUL-terminated string owned by the
    // caller.
    unsafe {
        let path = crate::paths::retired::entry_fix_fname(endpoint.as_ptr().cast());
        let path_bytes = CStr::from_ptr(path.cast()).to_bytes();
        let mut found = false;
        for w in watchers {
            let addr = crate::paths::retired::entry_fix_fname(address_ptr(w));
            found = path_bytes == CStr::from_ptr(addr.cast()).to_bytes();
            reovim_xfree(addr.cast());
            if found {
                break;
            }
        }
        reovim_xfree(path.cast());
        found
    }
}
unsafe extern "C" fn connection_native(w: *mut c_void, result: i32, _data: *mut c_void) {
    if result != 0 {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::AcceptFailed(result),
        );
        return;
    }
    // SAFETY: Invoked by `socket_watcher_start` on incoming client connections on the main thread.
    unsafe {
        channel::reovim_channel_from_connection_native(w);
    }
}
fn start(endpoint: Option<&CStr>) -> i32 {
    let Some(endpoint) = endpoint.filter(|e| !e.to_bytes().is_empty()) else {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::EmptyAddress,
        );
        return 1;
    };
    let endpoint_bytes = endpoint.to_bytes();
    let generated =
        is_server_name_only(endpoint_bytes).then(|| generate_address(Some(endpoint_bytes)));
    let init_addr = generated
        .as_ref()
        .map_or_else(|| endpoint.as_ptr().cast::<u8>(), |b| b.as_ptr());
    // SAFETY: Called on the main thread; `init_addr` is a valid NUL-terminated string and `w` is a
    // freshly allocated `SocketWatcher` owned by `SERVERS` upon successful start.
    unsafe {
        let w = reovim_xmalloc(WATCHER_SIZE);
        let mut result = socket::reovim_event_socket_socket_watcher_init(
            socket_host::socket_hf::main_loop(),
            w,
            init_addr,
        );
        if result < 0 {
            reovim_xfree(w);
            return result;
        }
        let w_addr_cstr = CStr::from_ptr(address_ptr(w).cast());
        let w_addr_bytes = w_addr_cstr.to_bytes();
        let duplicate = SERVERS.with(|s| {
            s.borrow()
                .watchers
                .iter()
                .any(|existing| w_addr_bytes == existing.addr.as_bytes())
        });
        if duplicate {
            super::libuv_proc::retired::log_server_event(
                super::libuv_proc::retired::ServerLogEvent::AlreadyListening(w_addr_bytes),
            );
            if let Some(sw) = socket::LiveSocketWatcher::from_raw(w) {
                let stream = sw.read_field::<*mut c_void>(socket_host::STREAM);
                if legacy::handle_kind(stream) == socket_host::TCP_TYPE {
                    legacy::free_addresses(sw.read_field(socket_host::ADDRINFO));
                }
            }
            socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
            return 2;
        }
        result = socket::reovim_event_socket_socket_watcher_start(w, 32, connection_native);
        if result < 0 {
            super::libuv_proc::retired::log_server_event(
                super::libuv_proc::retired::ServerLogEvent::StartFailed {
                    addr: w_addr_bytes,
                    status: result,
                },
            );
            socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
            return result;
        }
        SERVERS.with(|s| s.borrow_mut().push(w, w_addr_cstr.to_owned()));
        if *super::libuv_proc::retired::reovim_server_primary() == 0 {
            set_primary();
        }
        0
    }
}
fn init(endpoint: Option<&CStr>) -> bool {
    let mut source = ServerInitSource::CliArg;
    let env_cstr: CString;
    let generated_buf: [u8; 256];
    let effective: Option<&CStr> = match endpoint.filter(|e| !e.to_bytes().is_empty()) {
        Some(ep) => Some(ep),
        None => {
            if env_exists(c"NVIM_LISTEN_ADDRESS", true) {
                source = ServerInitSource::EnvVar;
                env_cstr = getenv_bytes(c"NVIM_LISTEN_ADDRESS")
                    .and_then(|b| CString::new(b).ok())
                    .unwrap_or_default();
                Some(env_cstr.as_c_str())
            } else {
                source = ServerInitSource::Generated;
                generated_buf = generate_address(None);
                CStr::from_bytes_until_nul(&generated_buf).ok()
            }
        }
    };
    let result = start(effective);
    if env_exists(c"__NVIM_TEST_LOG", false) {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::TestLog,
        );
    }
    let ok = source.is_start_ok(result);
    let unset_env = env_exists(c"NVIM_LISTEN_ADDRESS", false);
    if !ok || unset_env {
        // SAFETY: `effective` is null or a valid NUL-terminated string; static env key is valid.
        unsafe {
            if !ok {
                let err_ptr = effective.map_or(ptr::null(), |s| s.as_ptr().cast());
                super::libuv_proc::retired::reovim_server_init_error(
                    source.is_cli_arg(),
                    result,
                    err_ptr,
                );
            }
            if unset_env {
                os_unsetenv(c"NVIM_LISTEN_ADDRESS".as_ptr().cast());
            }
        }
    }
    ok
}
fn stop(endpoint: Option<&CStr>, keep: bool) -> bool {
    let Some(endpoint) = endpoint else {
        return false;
    };
    let mut addr = [0u8; 256];
    let source = endpoint.to_bytes();
    let len = source.len().min(addr.len() - 1);
    addr[..len].copy_from_slice(&source[..len]);
    let target = &addr[..len];
    let removed = SERVERS.with(|s| {
        let mut reg = s.borrow_mut();
        let pos = reg
            .watchers
            .iter()
            .position(|w| target == w.addr.as_bytes())?;
        Some(reg.swap_remove(pos))
    });
    let Some(w) = removed else {
        super::libuv_proc::retired::log_server_event(
            super::libuv_proc::retired::ServerLogEvent::NotListening(target),
        );
        return false;
    };
    // SAFETY: `w` was exclusively removed from `SERVERS` on the main thread;
    // `reovim_server_primary()` returns a valid NUL-terminated C string.
    let reset_primary = unsafe {
        socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
        !keep
            && target
                == CStr::from_ptr(super::libuv_proc::retired::reovim_server_primary().cast())
                    .to_bytes()
    };
    if reset_primary {
        set_primary();
    }
    true
}
/// # Safety
/// Retains Neovim's C RPC server entry point contract.
#[unsafe(export_name = "server_address_list")]
pub unsafe extern "C" fn entry_server_address_list(size: *mut usize) -> *mut *mut u8 {
    let watchers = SERVERS.with(|s| s.borrow().snapshot());
    // SAFETY: Caller passes a valid writable `size` out-pointer; each registered watcher owns a
    // valid NUL-terminated address buffer.
    unsafe {
        *size = watchers.len();
        if watchers.is_empty() {
            return ptr::null_mut();
        }
        let addrs = reovim_xcalloc(watchers.len(), mem::size_of::<*mut u8>()).cast::<*mut u8>();
        for (i, w) in watchers.into_iter().enumerate() {
            addrs.add(i).write(reovim_xstrdup(address_ptr(w)));
        }
        addrs
    }
}
pub use entry_server_address_list as reovim_server_address_list;

macro_rules! export {
    (opt_cstr $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C RPC server entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry(endpoint: *const u8 $(, $arg: $ty)*) -> $ret {
            // SAFETY: Caller passes null or a valid NUL-terminated string pointer.
            let endpoint = (!endpoint.is_null()).then(|| unsafe { CStr::from_ptr(endpoint.cast()) });
            $kernel(endpoint $(, $arg)*)
        }
        pub use $entry as $helper;
    };
    (safe_entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C RPC server entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            $kernel($($arg),*)
        }
        pub use $entry as $helper;
    };
}
export!(opt_cstr "server_init", entry_server_init, reovim_server_init, init, () -> bool);
export!(safe_entry "server_teardown", entry_server_teardown, reovim_server_teardown, teardown, () -> ());

pub(crate) use reovim_server_teardown as teardown_native;
export!(opt_cstr "server_address_new", entry_server_address_new, reovim_server_address_new, new_address, () -> *mut u8);
export!(opt_cstr "server_owns_pipe_address", entry_server_owns_pipe_address, reovim_server_owns_pipe_address, owns, () -> bool);
export!(opt_cstr "server_start", entry_server_start, reovim_server_start, start, () -> i32);
export!(opt_cstr "server_stop", entry_server_stop, reovim_server_stop, stop, (keep: bool) -> bool);

pub(crate) use reovim_server_init as server_init;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_address_formats_unix_windows_and_truncates_with_nul() {
        let (buf, used) = format_server_address(Some(b"/tmp/rvi"), b"nvim", 1234, 0, false);
        assert_eq!(&buf[..used], b"/tmp/rvi/nvim.1234.0");
        assert_eq!(buf[used], 0);

        let (buf, used) = format_server_address(None, b"nvim", 42, 7, true);
        assert_eq!(&buf[..used], br"\\.\pipe\nvim.42.7");
        assert_eq!(buf[used], 0);

        let long_dir = [b'x'; 260];
        let (buf, used) = format_server_address(Some(&long_dir), b"nvim", 1, 0, false);
        assert!(used >= buf.len());
        assert_eq!(buf[255], 0);
    }

    #[test]
    fn server_name_only_rejects_paths_and_tcp_endpoints() {
        assert!(is_server_name_only(b"nvim"));
        assert!(!is_server_name_only(b"/tmp/nvim.sock"));
        assert!(!is_server_name_only(b"127.0.0.1:6666"));
        assert!(!is_server_name_only(br"\\.\pipe\nvim"));
    }

    #[test]
    fn server_registry_tracks_counts_and_swap_remove_order() {
        let mut reg = ServerRegistry::default();
        assert_eq!(reg.next_count(), 0);
        assert_eq!(reg.next_count(), 1);
        assert_eq!(reg.first_addr(), None);

        let a = core::ptr::without_provenance_mut::<c_void>(0x1000);
        let b = core::ptr::without_provenance_mut::<c_void>(0x2000);
        let c = core::ptr::without_provenance_mut::<c_void>(0x3000);
        reg.push(a, CString::new("a").unwrap());
        reg.push(b, CString::new("b").unwrap());
        reg.push(c, CString::new("c").unwrap());
        assert_eq!(reg.first_addr(), Some(c"a"));
        assert_eq!(reg.snapshot(), vec![a, b, c]);

        // Removing the first swaps in the last, matching Neovim's server_stop behavior.
        assert_eq!(reg.swap_remove(0), a);
        assert_eq!(reg.first_addr(), Some(c"c"));
        assert_eq!(reg.snapshot(), vec![c, b]);

        assert_eq!(reg.take_all(), vec![c, b]);
        assert_eq!(reg.first_addr(), None);
        assert!(reg.snapshot().is_empty());
    }

    #[test]
    fn server_init_source_policy_matches_cli_env_and_generated_modes() {
        assert!(ServerInitSource::CliArg.is_start_ok(0));
        assert!(!ServerInitSource::CliArg.is_start_ok(-1));
        assert!(ServerInitSource::CliArg.is_cli_arg());

        assert!(ServerInitSource::EnvVar.is_start_ok(0));
        assert!(!ServerInitSource::EnvVar.is_start_ok(2));
        assert!(!ServerInitSource::EnvVar.is_cli_arg());

        assert!(ServerInitSource::Generated.is_start_ok(0));
        assert!(ServerInitSource::Generated.is_start_ok(-13));
        assert!(!ServerInitSource::Generated.is_cli_arg());
    }
}
