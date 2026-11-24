//! RPC server lifecycle and address-list ownership.
use super::{channel, socket, socket_host};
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
    use super::socket_host;
    use crate::{
        allocation::AllocationHost,
        garray::{ArrayHost, GArray},
    };
    #[inline(always)]
    pub(crate) fn allocation() -> *const AllocationHost {
        &raw const crate::foundations::memory_retired::reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn array() -> *const ArrayHost {
        &raw const crate::foundations::garray_retired::reovim_array_host
    }
    #[inline(always)]
    pub(crate) fn socket() -> *const socket_host::Host {
        &raw const crate::event::libuv_proc::retired::reovim_socket_host
    }
    #[inline(always)]
    pub(crate) fn watchers() -> *mut GArray {
        &raw mut crate::event::libuv_proc::retired::REOVIM_SERVER_WATCHERS
    }
    #[inline(always)]
    pub(crate) fn count() -> *mut u32 {
        &raw mut crate::event::libuv_proc::retired::REOVIM_SERVER_COUNT
    }
    #[inline(always)]
    pub(crate) fn name() -> *const u8 {
        (&raw const crate::startup::globals_retired::NameBuff).cast()
    }
    #[inline(always)]
    pub(crate) fn test_log() -> *const u8 {
        c"__NVIM_TEST_LOG".as_ptr().cast()
    }
}
unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_server_host
}
unsafe fn text<'a>(p: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(p.cast()).to_bytes() }
}
unsafe fn equal(a: *const u8, b: *const u8) -> bool {
    unsafe { text(a) == text(b) }
}
unsafe fn item(g: *mut GArray, i: i32) -> *mut c_void {
    unsafe { (*g).data.cast::<*mut c_void>().add(i as usize).read() }
}
unsafe fn address(w: *mut c_void, _h: &Host) -> *const u8 {
    unsafe { w.cast::<u8>().add(socket_host::ADDRESS) }
}
unsafe fn set_primary(g: *mut GArray, h: &Host) {
    unsafe {
        super::libuv_proc::retired::reovim_server_primary_set(if (*g).len > 0 {
            address(item(g, 0), h)
        } else {
            ptr::null()
        });
    }
}
unsafe fn free(w: *mut c_void, _data: *mut c_void, _h: &Host) {
    unsafe {
        reovim_xfree(w, server_hf::allocation());
    }
}
unsafe extern "C" fn free_native(w: *mut c_void, data: *mut c_void) {
    unsafe {
        free(w, data, native_host());
    }
}
unsafe fn close(w: *mut *mut c_void, _h: &Host) {
    unsafe {
        socket::reovim_event_socket_socket_watcher_close(
            *w,
            Some(free_native),
            server_hf::socket(),
        );
    }
}
unsafe fn teardown(h: &Host) {
    unsafe {
        let g = server_hf::watchers();
        if !(*g).data.is_null() {
            let mut i = 0;
            while i < (*g).len {
                close((*g).data.cast::<*mut c_void>().add(i as usize), h);
                i += 1;
            }
        }
        reovim_ga_clear(server_hf::array(), g);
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
unsafe fn new_address(name: *const u8, _h: &Host) -> *mut u8 {
    unsafe {
        let mut out = [0u8; 256];
        let mut used = 0;
        let dir = if WINDOWS {
            ptr::null_mut()
        } else {
            super::libuv_proc::retired::reovim_server_runtime_dir()
        };
        get_appname(true);
        if WINDOWS {
            append(&mut out, &mut used, b"\\\\.\\pipe\\");
        } else {
            append(&mut out, &mut used, text(dir));
            append(&mut out, &mut used, b"/");
        }
        append(
            &mut out,
            &mut used,
            text(if name.is_null() {
                server_hf::name()
            } else {
                name
            }),
        );
        append(&mut out, &mut used, b".");
        decimal(&mut out, &mut used, os_get_pid() as u64);
        append(&mut out, &mut used, b".");
        let count = *server_hf::count();
        *server_hf::count() = count.wrapping_add(1);
        decimal(&mut out, &mut used, count as u64);
        if !WINDOWS {
            reovim_xfree(dir.cast(), server_hf::allocation());
        }
        if used >= out.len() {
            super::libuv_proc::retired::reovim_server_log(4, out.as_ptr(), 0);
        }
        reovim_xstrdup(out.as_ptr(), server_hf::allocation())
    }
}
unsafe fn owns(endpoint: *const u8, h: &Host) -> bool {
    unsafe {
        let path = crate::paths::retired::entry_fix_fname(endpoint);
        let mut found = false;
        let mut i = 0;
        while i < (*server_hf::watchers()).len {
            let addr =
                crate::paths::retired::entry_fix_fname(address(item(server_hf::watchers(), i), h));
            found = equal(path, addr);
            reovim_xfree(addr.cast(), server_hf::allocation());
            if found {
                break;
            }
            i += 1;
        }
        reovim_xfree(path.cast(), server_hf::allocation());
        found
    }
}
unsafe fn connection(w: *mut c_void, result: i32, _data: *mut c_void, _h: &Host) {
    unsafe {
        if result != 0 {
            super::libuv_proc::retired::reovim_server_log(3, ptr::null(), result);
            return;
        }
        channel::reovim_channel_from_connection_native(w);
    }
}
unsafe extern "C" fn connection_native(w: *mut c_void, result: i32, data: *mut c_void) {
    unsafe {
        connection(w, result, data, native_host());
    }
}
unsafe fn start(endpoint: *const u8, h: &Host) -> i32 {
    unsafe {
        if endpoint.is_null() || *endpoint == 0 {
            super::libuv_proc::retired::reovim_server_log(0, ptr::null(), 0);
            return 1;
        }
        let is_name = !text(endpoint)
            .iter()
            .any(|&b| matches!(b, b':' | b'/' | b'\\'));
        let generated = if is_name {
            new_address(endpoint, h)
        } else {
            ptr::null_mut()
        };
        let w = reovim_xmalloc(WATCHER_SIZE, server_hf::allocation());
        let mut result = socket::reovim_event_socket_socket_watcher_init(
            socket_host::socket_hf::main_loop(),
            w,
            if is_name { generated } else { endpoint },
            server_hf::socket(),
        );
        reovim_xfree(generated.cast(), server_hf::allocation());
        if result < 0 {
            reovim_xfree(w, server_hf::allocation());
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
                if stream
                    .cast::<u8>()
                    .add(socket_host::HANDLE_TYPE)
                    .cast::<i32>()
                    .read()
                    == socket_host::TCP_TYPE
                {
                    socket_host::uv_freeaddrinfo(
                        w.cast::<u8>()
                            .add(socket_host::ADDRINFO)
                            .cast::<*mut c_void>()
                            .read(),
                    );
                }
                socket::reovim_event_socket_socket_watcher_close(
                    w,
                    Some(free_native),
                    server_hf::socket(),
                );
                return 2;
            }
            i += 1;
        }
        result = socket::reovim_event_socket_socket_watcher_start(
            w,
            32,
            connection_native,
            server_hf::socket(),
        );
        if result < 0 {
            super::libuv_proc::retired::reovim_server_log(2, address(w, h), result);
            socket::reovim_event_socket_socket_watcher_close(
                w,
                Some(free_native),
                server_hf::socket(),
            );
            return result;
        }
        reovim_ga_grow(server_hf::array(), server_hf::watchers(), 1);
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
    unsafe {
        reovim_ga_init(
            server_hf::array(),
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
            reovim_xfree(endpoint.cast_mut().cast(), server_hf::allocation());
        }
        ok
    }
}
unsafe fn stop(endpoint: *const u8, keep: bool, h: &Host) -> bool {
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
        socket::reovim_event_socket_socket_watcher_close(w, Some(free_native), server_hf::socket());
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
    unsafe {
        *size = (*server_hf::watchers()).len as usize;
        if *size == 0 {
            return ptr::null_mut();
        }
        let addrs = reovim_xcalloc(
            (*server_hf::watchers()).len as usize,
            mem::size_of::<*mut u8>(),
            server_hf::allocation(),
        )
        .cast::<*mut u8>();
        let mut i = 0;
        while i < (*server_hf::watchers()).len {
            addrs.add(i as usize).write(reovim_xstrdup(
                address(item(server_hf::watchers(), i), h),
                server_hf::allocation(),
            ));
            i += 1;
        }
        addrs
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub(crate) unsafe fn $helper($($arg: $ty,)* h: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*h) }
        }
        /// # Safety
        /// Retains Neovim's C RPC server entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
}
export!(entry "server_init", entry_server_init, reovim_server_init, init, (endpoint: *const u8) -> bool);
export!(entry "server_teardown", entry_server_teardown, reovim_server_teardown, teardown, () -> ());

pub(crate) unsafe fn teardown_native() {
    unsafe { reovim_server_teardown(native_host()) }
}
export!(entry "server_address_new", entry_server_address_new, reovim_server_address_new, new_address, (name: *const u8) -> *mut u8);
export!(entry "server_owns_pipe_address", entry_server_owns_pipe_address, reovim_server_owns_pipe_address, owns, (endpoint: *const u8) -> bool);
export!(entry "server_start", entry_server_start, reovim_server_start, start, (endpoint: *const u8) -> i32);
export!(entry "server_stop", entry_server_stop, reovim_server_stop, stop, (endpoint: *const u8, keep: bool) -> bool);
export!(entry "server_address_list", entry_server_address_list, reovim_server_address_list, list, (size: *mut usize) -> *mut *mut u8);

pub(crate) unsafe fn server_init(endpoint: *const u8) -> bool {
    unsafe { reovim_server_init(endpoint, crate::host_tables::server()) }
}
