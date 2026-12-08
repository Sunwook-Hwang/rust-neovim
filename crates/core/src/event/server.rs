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
    garray::{GArray, reovim_ga_clear, reovim_ga_grow, reovim_ga_init},
};
use core::{ffi::c_void, mem, ptr};
use std::ffi::CStr;
const WATCHER_SIZE: usize = 576;
pub(crate) const WINDOWS: bool = cfg!(windows);
pub type Host = u8;
pub(crate) mod server_hf {
    use crate::garray::GArray;
    #[inline(always)]
    pub(crate) fn watchers() -> *mut GArray {
        crate::event::libuv_proc::retired::REOVIM_SERVER_WATCHERS.get()
    }
    #[inline(always)]
    pub(crate) fn count() -> *mut u32 {
        crate::event::libuv_proc::retired::REOVIM_SERVER_COUNT.get()
    }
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
unsafe fn text<'a>(p: *const u8) -> &'a [u8] {
    // SAFETY: Caller passes a valid NUL-terminated string pointer outliving `'a`.
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
#[inline(always)]
fn address_ptr(w: *mut c_void) -> *const u8 {
    w.cast::<u8>().wrapping_add(socket_host::ADDRESS)
}
unsafe fn watchers_slice<'a>(g: *const GArray) -> &'a [*mut c_void] {
    // SAFETY: Caller passes an initialized `GArray` of `*mut c_void` server watchers.
    unsafe {
        let len = (*g).len.max(0) as usize;
        if len == 0 || (*g).data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts((*g).data.cast::<*mut c_void>(), len)
        }
    }
}
unsafe fn set_primary(g: *mut GArray) {
    // SAFETY: Called on the main thread with the initialized server watcher array `g`.
    unsafe {
        let first = watchers_slice(g).first().copied();
        super::libuv_proc::retired::reovim_server_primary_set(
            first.map_or(ptr::null(), address_ptr),
        );
    }
}
unsafe extern "C" fn free_native(w: *mut c_void, _data: *mut c_void) {
    // SAFETY: Invoked by `socket_watcher_close` when heap-allocated `SocketWatcher` `w` is ready to be freed.
    unsafe {
        reovim_xfree(w);
    }
}
unsafe fn teardown() {
    // SAFETY: Called once during main-thread shutdown with exclusive access to `watchers`.
    unsafe {
        let g = server_hf::watchers();
        for &w in watchers_slice(g) {
            socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
        }
        reovim_ga_clear(g);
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
unsafe fn new_address(name: *const u8) -> *mut u8 {
    // SAFETY: Called on the main thread with null or a valid NUL-terminated `name`.
    unsafe {
        let dir = if WINDOWS {
            ptr::null_mut()
        } else {
            super::libuv_proc::retired::reovim_server_runtime_dir()
        };
        get_appname(true);
        let count = *server_hf::count();
        *server_hf::count() = count.wrapping_add(1);
        let dir_slice = if WINDOWS { None } else { Some(text(dir)) };
        let name_slice = text(if name.is_null() {
            server_hf::name()
        } else {
            name
        });
        let (out, used) =
            format_server_address(dir_slice, name_slice, os_get_pid() as u64, count, WINDOWS);
        if !WINDOWS {
            reovim_xfree(dir.cast());
        }
        if used >= out.len() {
            super::libuv_proc::retired::reovim_server_log(4, out.as_ptr(), 0);
        }
        reovim_xstrdup(out.as_ptr())
    }
}
unsafe fn owns(endpoint: *const u8) -> bool {
    // SAFETY: Called on the main thread with a valid NUL-terminated `endpoint`.
    unsafe {
        let path = crate::paths::retired::entry_fix_fname(endpoint);
        let path_bytes = text(path);
        let mut found = false;
        for &w in watchers_slice(server_hf::watchers()) {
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
            super::libuv_proc::retired::reovim_server_log(3, ptr::null(), result);
            return;
        }
        channel::reovim_channel_from_connection_native(w);
    }
}
unsafe fn start(endpoint: *const u8) -> i32 {
    // SAFETY: Called on the main thread with null or a valid NUL-terminated `endpoint`.
    unsafe {
        if endpoint.is_null() || *endpoint == 0 {
            super::libuv_proc::retired::reovim_server_log(0, ptr::null(), 0);
            return 1;
        }
        let is_name = is_server_name_only(text(endpoint));
        let generated = if is_name {
            new_address(endpoint)
        } else {
            ptr::null_mut()
        };
        let w = reovim_xmalloc(WATCHER_SIZE);
        let mut result = socket::reovim_event_socket_socket_watcher_init(
            socket_host::socket_hf::main_loop(),
            w,
            if is_name { generated } else { endpoint },
        );
        reovim_xfree(generated.cast());
        if result < 0 {
            reovim_xfree(w);
            return result;
        }
        let w_addr = address_ptr(w);
        let w_addr_bytes = text(w_addr);
        for &existing in watchers_slice(server_hf::watchers()) {
            if w_addr_bytes == text(address_ptr(existing)) {
                super::libuv_proc::retired::reovim_server_log(1, w_addr, 0);
                let stream = w
                    .cast::<u8>()
                    .add(socket_host::STREAM)
                    .cast::<*mut c_void>()
                    .read();
                if legacy::handle_kind(stream) == socket_host::TCP_TYPE {
                    legacy::free_addresses(
                        w.cast::<u8>()
                            .add(socket_host::ADDRINFO)
                            .cast::<*mut c_void>()
                            .read(),
                    );
                }
                socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
                return 2;
            }
        }
        result = socket::reovim_event_socket_socket_watcher_start(w, 32, connection_native);
        if result < 0 {
            super::libuv_proc::retired::reovim_server_log(2, w_addr, result);
            socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
            return result;
        }
        reovim_ga_grow(server_hf::watchers(), 1);
        (*server_hf::watchers())
            .data
            .cast::<*mut c_void>()
            .add((*server_hf::watchers()).len as usize)
            .write(w);
        (*server_hf::watchers()).len += 1;
        if *super::libuv_proc::retired::reovim_server_primary() == 0 {
            set_primary(server_hf::watchers());
        }
        0
    }
}
unsafe fn init(mut endpoint: *const u8) -> bool {
    // SAFETY: Called once during main-thread startup with null or a NUL-terminated `endpoint`.
    unsafe {
        reovim_ga_init(
            server_hf::watchers(),
            mem::size_of::<*mut c_void>() as i32,
            1,
        );
        let mut owned = false;
        let mut supplied = 1;
        let env = c"NVIM_LISTEN_ADDRESS".as_ptr().cast();
        if endpoint.is_null() || *endpoint == 0 {
            if reovim_os_env_exists(env, true) {
                supplied = 0;
                endpoint = os_getenv(env);
            } else {
                supplied = -1;
                endpoint = new_address(ptr::null());
            }
            owned = true;
        }
        let result = start(endpoint);
        if reovim_os_env_exists(server_hf::test_log(), false) {
            super::libuv_proc::retired::reovim_server_log(5, ptr::null(), 0);
        }
        let ok = result == 0 || supplied == -1;
        if !ok {
            super::libuv_proc::retired::reovim_server_init_error(supplied == 1, result, endpoint);
        }
        if reovim_os_env_exists(env, false) {
            os_unsetenv(env);
        }
        if owned {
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
        let g = server_hf::watchers();
        let watchers = watchers_slice(g);
        let Some(pos) = watchers
            .iter()
            .position(|&w| target == text(address_ptr(w)))
        else {
            super::libuv_proc::retired::reovim_server_log(6, addr.as_ptr(), 0);
            return false;
        };
        let w = watchers[pos];
        let last = watchers[watchers.len() - 1];
        socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
        if pos != watchers.len() - 1 {
            (*g).data.cast::<*mut c_void>().add(pos).write(last);
        }
        (*g).len -= 1;
        if !keep && target == text(super::libuv_proc::retired::reovim_server_primary()) {
            set_primary(g);
        }
        true
    }
}
unsafe fn list(size: *mut usize) -> *mut *mut u8 {
    // SAFETY: Called on the main thread with a valid writable `size` out-pointer.
    unsafe {
        let watchers = watchers_slice(server_hf::watchers());
        *size = watchers.len();
        if watchers.is_empty() {
            return ptr::null_mut();
        }
        let addrs = reovim_xcalloc(watchers.len(), mem::size_of::<*mut u8>()).cast::<*mut u8>();
        for (i, &w) in watchers.iter().enumerate() {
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
}
export!(entry "server_init", entry_server_init, reovim_server_init, init, (endpoint: *const u8) -> bool);
export!(entry "server_teardown", entry_server_teardown, reovim_server_teardown, teardown, () -> ());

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
}
