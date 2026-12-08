//! RPC server lifecycle and address-list ownership.
use super::{channel, socket, socket_host};
use crate::runtime_rs::uv::legacy;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xstrdup},
    environment::{
        access::{os_getenv, os_unsetenv, reovim_os_env_exists},
        identity::os_get_pid,
        stdpaths::get_appname,
    },
};
use core::{ffi::c_void, mem, ptr};
use std::ffi::CStr;
const WATCHER_SIZE: usize = 576;
pub(crate) const WINDOWS: bool = cfg!(windows);
pub type Host = u8;
pub(crate) mod server_hf {
    #[inline(always)]
    pub(crate) fn name() -> *const u8 {
        crate::startup::globals_retired::NameBuff
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn test_log() -> *const u8 {
        c"__NVIM_TEST_LOG".as_ptr().cast()
    }
}

/// Safe Rust registry of active RPC server watchers and address sequence counter,
/// replacing the C-ported `REOVIM_SERVER_WATCHERS` `GArray` and `REOVIM_SERVER_COUNT` global.
#[derive(Default)]
struct ServerRegistry {
    watchers: Vec<*mut c_void>,
    count: u32,
}

impl ServerRegistry {
    fn next_count(&mut self) -> u32 {
        let current = self.count;
        self.count = current.wrapping_add(1);
        current
    }

    fn first(&self) -> Option<*mut c_void> {
        self.watchers.first().copied()
    }

    fn push(&mut self, watcher: *mut c_void) {
        self.watchers.push(watcher);
    }

    fn swap_remove(&mut self, idx: usize) -> *mut c_void {
        self.watchers.swap_remove(idx)
    }

    fn snapshot(&self) -> Vec<*mut c_void> {
        self.watchers.clone()
    }

    fn take_all(&mut self) -> Vec<*mut c_void> {
        core::mem::take(&mut self.watchers)
    }
}

thread_local! {
    static SERVERS: core::cell::RefCell<ServerRegistry> =
        core::cell::RefCell::new(ServerRegistry::default());
}

unsafe fn text<'a>(p: *const u8) -> &'a [u8] {
    // SAFETY: Caller passes a valid NUL-terminated string pointer outliving `'a`.
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
#[inline(always)]
fn address_ptr(w: *mut c_void) -> *const u8 {
    w.cast::<u8>().wrapping_add(socket_host::ADDRESS)
}
fn set_primary() {
    let first = SERVERS.with(|s| s.borrow().first());
    // SAFETY: Called on the main thread; first registered watcher (if any) owns a live NUL-terminated address.
    let addr = unsafe { first.map(|w| core::ffi::CStr::from_ptr(address_ptr(w).cast())) };
    super::libuv_proc::retired::reovim_server_primary_set(addr);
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
    // SAFETY: Called on the main thread; runtime dir and appname are valid NUL-terminated C strings.
    let (out, used) = unsafe {
        let dir = if WINDOWS {
            ptr::null_mut()
        } else {
            super::libuv_proc::retired::reovim_server_runtime_dir()
        };
        get_appname(true);
        let dir_slice = if WINDOWS { None } else { Some(text(dir)) };
        let name_slice = name.unwrap_or_else(|| text(server_hf::name()));
        let formatted =
            format_server_address(dir_slice, name_slice, os_get_pid() as u64, count, WINDOWS);
        if !WINDOWS {
            reovim_xfree(dir.cast());
        }
        formatted
    };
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
unsafe fn new_address(name: *const u8) -> *mut u8 {
    // SAFETY: Called on the main thread with null or a valid NUL-terminated `name`.
    unsafe {
        let out = generate_address((!name.is_null()).then(|| text(name)));
        reovim_xstrdup(out.as_ptr())
    }
}
unsafe fn owns(endpoint: *const u8) -> bool {
    // SAFETY: Called on the main thread with a valid NUL-terminated `endpoint`.
    unsafe {
        let path = crate::paths::retired::entry_fix_fname(endpoint);
        let path_bytes = text(path);
        let watchers = SERVERS.with(|s| s.borrow().snapshot());
        let mut found = false;
        for w in watchers {
            let addr = crate::paths::retired::entry_fix_fname(address_ptr(w));
            found = path_bytes == text(addr);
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
    // SAFETY: Invoked by `socket_watcher_start` on incoming client connections on the main thread.
    unsafe {
        if result != 0 {
            super::libuv_proc::retired::log_server_event(
                super::libuv_proc::retired::ServerLogEvent::AcceptFailed(result),
            );
            return;
        }
        channel::reovim_channel_from_connection_native(w);
    }
}
unsafe fn start(endpoint: *const u8) -> i32 {
    // SAFETY: Called on the main thread with null or a valid NUL-terminated `endpoint`.
    unsafe {
        if endpoint.is_null() || *endpoint == 0 {
            super::libuv_proc::retired::log_server_event(
                super::libuv_proc::retired::ServerLogEvent::EmptyAddress,
            );
            return 1;
        }
        let endpoint_bytes = text(endpoint);
        let is_name = is_server_name_only(endpoint_bytes);
        let generated = if is_name {
            Some(generate_address(Some(endpoint_bytes)))
        } else {
            None
        };
        let w = reovim_xmalloc(WATCHER_SIZE);
        let mut result = socket::reovim_event_socket_socket_watcher_init(
            socket_host::socket_hf::main_loop(),
            w,
            generated.as_ref().map_or(endpoint, |b| b.as_ptr()),
        );
        if result < 0 {
            reovim_xfree(w);
            return result;
        }
        let w_addr = address_ptr(w);
        let w_addr_bytes = text(w_addr);
        let duplicate = SERVERS.with(|s| {
            s.borrow()
                .watchers
                .iter()
                .any(|&existing| w_addr_bytes == text(address_ptr(existing)))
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
        SERVERS.with(|s| s.borrow_mut().push(w));
        if *super::libuv_proc::retired::reovim_server_primary() == 0 {
            set_primary();
        }
        0
    }
}
unsafe fn init(mut endpoint: *const u8) -> bool {
    // SAFETY: Called once during main-thread startup with null or a NUL-terminated `endpoint`.
    unsafe {
        let mut owned_env = false;
        let generated_buf: [u8; 256];
        let mut source = ServerInitSource::CliArg;
        let env = c"NVIM_LISTEN_ADDRESS".as_ptr().cast();
        if endpoint.is_null() || *endpoint == 0 {
            if reovim_os_env_exists(env, true) {
                source = ServerInitSource::EnvVar;
                endpoint = os_getenv(env);
                owned_env = true;
            } else {
                source = ServerInitSource::Generated;
                generated_buf = generate_address(None);
                endpoint = generated_buf.as_ptr();
            }
        }
        let result = start(endpoint);
        if reovim_os_env_exists(server_hf::test_log(), false) {
            super::libuv_proc::retired::log_server_event(
                super::libuv_proc::retired::ServerLogEvent::TestLog,
            );
        }
        let ok = source.is_start_ok(result);
        if !ok {
            super::libuv_proc::retired::reovim_server_init_error(
                source.is_cli_arg(),
                result,
                endpoint,
            );
        }
        if reovim_os_env_exists(env, false) {
            os_unsetenv(env);
        }
        if owned_env {
            reovim_xfree(endpoint.cast_mut().cast());
        }
        ok
    }
}
unsafe fn stop(endpoint: *const u8, keep: bool) -> bool {
    // SAFETY: Called on the main thread with a valid NUL-terminated `endpoint`.
    unsafe {
        let mut addr = [0u8; 256];
        let source = text(endpoint);
        let len = source.len().min(addr.len() - 1);
        addr[..len].copy_from_slice(&source[..len]);
        let target = &addr[..len];
        let removed = SERVERS.with(|s| {
            let mut reg = s.borrow_mut();
            let pos = reg
                .watchers
                .iter()
                .position(|&w| target == text(address_ptr(w)))?;
            Some(reg.swap_remove(pos))
        });
        let Some(w) = removed else {
            super::libuv_proc::retired::log_server_event(
                super::libuv_proc::retired::ServerLogEvent::NotListening(target),
            );
            return false;
        };
        socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
        if !keep && target == text(super::libuv_proc::retired::reovim_server_primary()) {
            set_primary();
        }
        true
    }
}
unsafe fn list(size: *mut usize) -> *mut *mut u8 {
    // SAFETY: Called on the main thread with a valid writable `size` out-pointer.
    unsafe {
        let watchers = SERVERS.with(|s| s.borrow().snapshot());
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
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C RPC server entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this RPC server entry point.
            unsafe { $kernel($($arg),*) }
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
export!(entry "server_init", entry_server_init, reovim_server_init, init, (endpoint: *const u8) -> bool);
export!(safe_entry "server_teardown", entry_server_teardown, reovim_server_teardown, teardown, () -> ());

pub(crate) use reovim_server_teardown as teardown_native;
export!(entry "server_address_new", entry_server_address_new, reovim_server_address_new, new_address, (name: *const u8) -> *mut u8);
export!(entry "server_owns_pipe_address", entry_server_owns_pipe_address, reovim_server_owns_pipe_address, owns, (endpoint: *const u8) -> bool);
export!(entry "server_start", entry_server_start, reovim_server_start, start, (endpoint: *const u8) -> i32);
export!(entry "server_stop", entry_server_stop, reovim_server_stop, stop, (endpoint: *const u8, keep: bool) -> bool);
export!(entry "server_address_list", entry_server_address_list, reovim_server_address_list, list, (size: *mut usize) -> *mut *mut u8);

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
        assert_eq!(reg.first(), None);

        let a = core::ptr::without_provenance_mut::<c_void>(0x1000);
        let b = core::ptr::without_provenance_mut::<c_void>(0x2000);
        let c = core::ptr::without_provenance_mut::<c_void>(0x3000);
        reg.push(a);
        reg.push(b);
        reg.push(c);
        assert_eq!(reg.first(), Some(a));
        assert_eq!(reg.snapshot(), vec![a, b, c]);

        // Removing the first swaps in the last, matching Neovim's server_stop behavior.
        assert_eq!(reg.swap_remove(0), a);
        assert_eq!(reg.first(), Some(c));
        assert_eq!(reg.snapshot(), vec![c, b]);

        assert_eq!(reg.take_all(), vec![c, b]);
        assert_eq!(reg.first(), None);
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
