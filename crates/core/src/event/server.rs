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
unsafe fn native_host() -> &'static Host {
    &0
}
unsafe fn text<'a>(p: *const u8) -> &'a [u8] {
    // SAFETY: Caller passes a valid NUL-terminated string pointer outliving `'a`.
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn equal(a: *const u8, b: *const u8) -> bool {
    // SAFETY: Caller passes valid NUL-terminated string pointers `a` and `b`.
    unsafe { text(a) == text(b) }
}
unsafe fn item(g: *mut GArray, i: i32) -> *mut c_void {
    // SAFETY: Caller guarantees `0 <= i < (*g).len` and `(*g).data` holds `*mut c_void` elements.
    unsafe { (*g).data.cast::<*mut c_void>().add(i as usize).read() }
}
unsafe fn address(w: *mut c_void, _h: &Host) -> *const u8 {
    // SAFETY: Caller passes a valid `SocketWatcher` pointer.
    unsafe { w.cast::<u8>().add(socket_host::ADDRESS) }
}
unsafe fn set_primary(g: *mut GArray, h: &Host) {
    // SAFETY: Called on the main thread with the initialized server watcher array `g`.
    unsafe {
        super::libuv_proc::retired::reovim_server_primary_set(if (*g).len > 0 {
            address(item(g, 0), h)
        } else {
            ptr::null()
        });
    }
}
unsafe fn free(w: *mut c_void, _data: *mut c_void, _h: &Host) {
    // SAFETY: `w` is a heap-allocated `SocketWatcher` being released on close.
    unsafe {
        reovim_xfree(w);
    }
}
unsafe extern "C" fn free_native(w: *mut c_void, data: *mut c_void) {
    // SAFETY: Invoked by `socket_watcher_close` when `w` is ready to be freed.
    unsafe {
        free(w, data, native_host());
    }
}
unsafe fn close(w: *mut *mut c_void, _h: &Host) {
    // SAFETY: `*w` points to a live `SocketWatcher`.
    unsafe {
        socket::reovim_event_socket_socket_watcher_close(*w, Some(free_native));
    }
}
unsafe fn teardown(h: &Host) {
    // SAFETY: Called once during main-thread shutdown with exclusive access to `watchers`.
    unsafe {
        let g = server_hf::watchers();
        if !(*g).data.is_null() {
            let mut i = 0;
            while i < (*g).len {
                close((*g).data.cast::<*mut c_void>().add(i as usize), h);
                i += 1;
            }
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
unsafe fn new_address(name: *const u8, _h: &Host) -> *mut u8 {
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
unsafe fn owns(endpoint: *const u8, h: &Host) -> bool {
    // SAFETY: Called on the main thread with a valid NUL-terminated `endpoint`.
    unsafe {
        let path = crate::paths::retired::entry_fix_fname(endpoint);
        let mut found = false;
        let mut i = 0;
        while i < (*server_hf::watchers()).len {
            let addr =
                crate::paths::retired::entry_fix_fname(address(item(server_hf::watchers(), i), h));
            found = equal(path, addr);
            reovim_xfree(addr.cast());
            if found {
                break;
            }
            i += 1;
        }
        reovim_xfree(path.cast());
        found
    }
}
unsafe fn connection(w: *mut c_void, result: i32, _data: *mut c_void, _h: &Host) {
    // SAFETY: Invoked on the main thread when a client connects to watcher `w`.
    unsafe {
        if result != 0 {
            super::libuv_proc::retired::reovim_server_log(3, ptr::null(), result);
            return;
        }
        channel::reovim_channel_from_connection_native(w);
    }
}
unsafe extern "C" fn connection_native(w: *mut c_void, result: i32, data: *mut c_void) {
    // SAFETY: Invoked by `socket_watcher_start` on incoming client connections.
    unsafe {
        connection(w, result, data, native_host());
    }
}
unsafe fn start(endpoint: *const u8, h: &Host) -> i32 {
    // SAFETY: Called on the main thread with null or a valid NUL-terminated `endpoint`.
    unsafe {
        if endpoint.is_null() || *endpoint == 0 {
            super::libuv_proc::retired::reovim_server_log(0, ptr::null(), 0);
            return 1;
        }
        let is_name = is_server_name_only(text(endpoint));
        let generated = if is_name {
            new_address(endpoint, h)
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
        let mut i = 0;
        while i < (*server_hf::watchers()).len {
            if equal(address(w, h), address(item(server_hf::watchers(), i), h)) {
                super::libuv_proc::retired::reovim_server_log(1, address(w, h), 0);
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
            i += 1;
        }
        result = socket::reovim_event_socket_socket_watcher_start(w, 32, connection_native);
        if result < 0 {
            super::libuv_proc::retired::reovim_server_log(2, address(w, h), result);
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
            set_primary(server_hf::watchers(), h);
        }
        0
    }
}
unsafe fn init(mut endpoint: *const u8, h: &Host) -> bool {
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
                endpoint = new_address(ptr::null(), h);
            }
            owned = true;
        }
        let result = start(endpoint, h);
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
unsafe fn stop(endpoint: *const u8, keep: bool, h: &Host) -> bool {
    // SAFETY: Called on the main thread with a valid NUL-terminated `endpoint`.
    unsafe {
        let mut addr = [0u8; 256];
        let source = text(endpoint);
        let len = source.len().min(addr.len() - 1);
        ptr::copy_nonoverlapping(source.as_ptr(), addr.as_mut_ptr(), len);
        let g = server_hf::watchers();
        let mut i = 0;
        while i < (*g).len && !equal(addr.as_ptr(), address(item(g, i), h)) {
            i += 1;
        }
        if i >= (*g).len {
            super::libuv_proc::retired::reovim_server_log(6, addr.as_ptr(), 0);
            return false;
        }
        let w = item(g, i);
        socket::reovim_event_socket_socket_watcher_close(w, Some(free_native));
        if i != (*g).len - 1 {
            let last = item(g, (*g).len - 1);
            (*g).data.cast::<*mut c_void>().add(i as usize).write(last);
        }
        (*g).len -= 1;
        if !keep
            && equal(
                addr.as_ptr(),
                super::libuv_proc::retired::reovim_server_primary(),
            )
        {
            set_primary(g, h);
        }
        true
    }
}
unsafe fn list(size: *mut usize, h: &Host) -> *mut *mut u8 {
    // SAFETY: Called on the main thread with a valid writable `size` out-pointer.
    unsafe {
        *size = (*server_hf::watchers()).len as usize;
        if *size == 0 {
            return ptr::null_mut();
        }
        let addrs = reovim_xcalloc(
            (*server_hf::watchers()).len as usize,
            mem::size_of::<*mut u8>(),
        )
        .cast::<*mut u8>();
        let mut i = 0;
        while i < (*server_hf::watchers()).len {
            addrs
                .add(i as usize)
                .write(reovim_xstrdup(address(item(server_hf::watchers(), i), h)));
            i += 1;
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
            unsafe { $kernel($($arg,)* native_host()) }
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
