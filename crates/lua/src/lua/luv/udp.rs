//! Rust `luv` UDP handle (`uv_udp`).

use super::posix as libc;
use core::ffi::c_void;
use core::mem::{MaybeUninit, size_of};
use core::ptr;

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

use super::tcp::{check_address, push_sockaddr};
use super::{
    CallbackSlot, HandleKind, LuvStack, ReqKind, SafeMethod, context, handle, push_status, req,
    stream,
};

const UDP_PARTIAL: u32 = 2;
const UDP_MMSG_CHUNK: u32 = 8;
const UDP_MMSG_FREE: u32 = 16;
const UDP_RECVMMSG: u32 = 256;

/// Pure Safe Rust byte length to copy for an IPv4 or IPv6 `sockaddr`.
pub fn sockaddr_copy_len(sa_family: i32) -> usize {
    if sa_family == libc::AF_INET6 {
        size_of::<libc::sockaddr_in6>()
    } else {
        size_of::<libc::sockaddr_in>()
    }
}

/// Pure Safe Rust check for whether a UDP receive buffer should be freed immediately.
pub fn udp_recv_should_free_buf(flags: u32) -> bool {
    flags & UDP_MMSG_CHUNK == 0
}

/// Pure Safe Rust flag composition for `uv_udp_init_ex`.
pub fn udp_init_flags(family: u32, mmsgs: i32) -> u32 {
    if mmsgs > 1 {
        family | UDP_RECVMMSG
    } else {
        family
    }
}

/// Pure Safe Rust receive buffer size for `recvmmsg` batching.
pub fn udp_mmsg_alloc_len(count: usize) -> usize {
    (64 * 1024_usize).saturating_mul(count)
}

#[repr(C)]
struct UvBuf {
    base: *mut u8,
    len: usize,
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_udp", luv_new_udp),
    (c"udp_open", luv_udp_open),
    (c"udp_bind", luv_udp_bind),
    (c"udp_connect", luv_udp_connect),
    (c"udp_getsockname", luv_udp_getsockname),
    (c"udp_getpeername", luv_udp_getpeername),
    (c"udp_set_membership", luv_udp_set_membership),
    (c"udp_set_source_membership", luv_udp_set_source_membership),
    (c"udp_set_multicast_loop", luv_udp_set_multicast_loop),
    (c"udp_set_multicast_ttl", luv_udp_set_multicast_ttl),
    (
        c"udp_set_multicast_interface",
        luv_udp_set_multicast_interface,
    ),
    (c"udp_set_broadcast", luv_udp_set_broadcast),
    (c"udp_set_ttl", luv_udp_set_ttl),
    (c"udp_send", luv_udp_send),
    (c"udp_try_send", luv_udp_try_send),
    (c"udp_try_send2", luv_udp_try_send2),
    (c"udp_recv_start", luv_udp_recv_start),
    (c"udp_recv_stop", luv_udp_recv_stop),
    (c"udp_get_send_queue_size", luv_udp_get_send_queue_size),
    (c"udp_get_send_queue_count", luv_udp_get_send_queue_count),
];

pub(super) const METHODS: &[SafeMethod] = &[
    (c"open", luv_udp_open),
    (c"bind", luv_udp_bind),
    (c"connect", luv_udp_connect),
    (c"getsockname", luv_udp_getsockname),
    (c"getpeername", luv_udp_getpeername),
    (c"set_membership", luv_udp_set_membership),
    (c"set_source_membership", luv_udp_set_source_membership),
    (c"set_multicast_loop", luv_udp_set_multicast_loop),
    (c"set_multicast_ttl", luv_udp_set_multicast_ttl),
    (c"set_multicast_interface", luv_udp_set_multicast_interface),
    (c"set_broadcast", luv_udp_set_broadcast),
    (c"set_ttl", luv_udp_set_ttl),
    (c"send", luv_udp_send),
    (c"try_send", luv_udp_try_send),
    (c"try_send2", luv_udp_try_send2),
    (c"recv_start", luv_udp_recv_start),
    (c"recv_stop", luv_udp_recv_stop),
    (c"get_send_queue_size", luv_udp_get_send_queue_size),
    (c"get_send_queue_count", luv_udp_get_send_queue_count),
];

/// Register `uv_udp` metatable and module functions.
///
unsafe extern "C" fn udp_alloc_cb(raw: *mut c_void, suggested: usize, buf: *mut c_void) {
    // SAFETY: `buf` points to a writable `uv_buf_t`; allocated with `libc::malloc` and freed in `udp_recv_cb`.
    unsafe {
        let len = if libuv::uv_udp_using_recvmmsg(raw) != 0 {
            let data = handle::data(raw);
            let count = (*data).extra.addr();
            udp_mmsg_alloc_len(count)
        } else {
            suggested
        };
        let ptr = libc::malloc(len).cast::<u8>();
        let out = &mut *buf.cast::<UvBuf>();
        out.base = ptr;
        out.len = if ptr.is_null() { 0 } else { len };
    }
}

unsafe extern "C" fn udp_recv_cb(
    raw: *mut c_void,
    nread: isize,
    buf: *const c_void,
    addr: *const c_void,
    flags: u32,
) {
    // SAFETY: libuv supplies the received bytes and flags that describe who
    // owns the allocation. A recvmmsg chunk can point inside a shared buffer.
    unsafe {
        let buffer = buf.cast::<UvBuf>().as_ref();
        let base = buffer.map_or(ptr::null_mut(), |buffer| buffer.base);
        if flags & UDP_MMSG_FREE != 0 {
            libc::free(base.cast());
            return;
        }

        let data = handle::data(raw);
        if data.is_null() {
            if flags & UDP_MMSG_CHUNK == 0 {
                libc::free(base.cast());
            }
            return;
        }
        let l = (*(*data).ctx).state;
        push_status(l, if nread < 0 { nread as i32 } else { 0 });
        if nread < 0 || (nread == 0 && addr.is_null()) {
            luajit::lua_pushnil(l);
        } else if nread == 0 {
            luajit::lua_pushstring(l, c"".as_ptr().cast());
        } else {
            luajit::lua_pushlstring(l, base, nread as usize);
        }
        if udp_recv_should_free_buf(flags) {
            libc::free(base.cast());
        }

        if addr.is_null() {
            luajit::lua_pushnil(l);
        } else {
            let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
            let sa = &*addr.cast::<libc::sockaddr>();
            let copy_len = sockaddr_copy_len(i32::from(sa.sa_family));
            ptr::copy_nonoverlapping(addr.cast::<u8>(), storage.as_mut_ptr().cast(), copy_len);
            push_sockaddr(l, storage.assume_init_ref());
        }

        luajit::lua_createtable(l, 0, 2);
        for (mask, name) in [(UDP_PARTIAL, c"partial"), (UDP_MMSG_CHUNK, c"mmsg_chunk")] {
            if flags & mask != 0 {
                luajit::lua_pushboolean(l, 1);
                luajit::lua_setfield(l, -2, name.as_ptr().cast());
            }
        }
        handle::call_callback(data, CallbackSlot::Event, 4);
    }
}

unsafe extern "C" fn udp_send_cb(raw_req: *mut c_void, status: i32) {
    // SAFETY: The send submission owns its request through this callback.
    unsafe { stream::complete(raw_req, status) };
}

fn parse_udp_init_options(s: LuvStack) -> (u32, i32) {
    s.set_top(1);
    let mut mmsgs = 1;
    let family = match s.type_at(1) {
        0 => 0,
        3 | 4 if s.is_number(1) => s.to_integer(1) as u32,
        4 => super::dns::af_string_to_num(s.bytes_at(1)) as u32,
        5 => {
            s.get_field(1, c"family");
            let family = if s.is_number(-1) {
                s.to_integer(-1) as u32 & 0xff
            } else if s.type_at(-1) == 4 {
                super::dns::af_string_to_num(s.bytes_at(-1)) as u32
            } else if s.type_at(-1) == 0 {
                0
            } else {
                s.arg_error(1, c"family must be string or integer if set");
            };
            s.set_top(-2);
            s.get_field(1, c"mmsgs");
            if s.is_number(-1) {
                mmsgs = s.to_number(-1) as i32;
            } else if s.type_at(-1) != 0 {
                s.arg_error(1, c"mmsgs must be integer if set");
            }
            s.set_top(-2);
            family
        }
        _ => s.arg_error(1, c"expected table, string, or integer"),
    };
    (udp_init_flags(family, mmsgs), mmsgs)
}

fn luv_new_udp(s: LuvStack) -> i32 {
    let (flags, mmsgs) = parse_udp_init_options(s);
    // SAFETY: `s.raw()` is a live Lua state; `handle::alloc` and `uv_udp_init_ex` initialize the handle.
    unsafe {
        let ctx = context(s.raw());
        let raw = handle::alloc(s.raw(), HandleKind::Udp);
        let ret = libuv::uv_udp_init_ex((*ctx).loop_, raw, flags);
        if ret < 0 {
            handle::discard_uninitialized(s.raw(), raw);
            return s.push_error(ret);
        }
        let data = handle::setup(s.raw(), ctx, raw, HandleKind::Udp);
        (*data).extra = ptr::without_provenance_mut(mmsgs as usize);
    }
    1
}

fn parse_udp_open_flags(s: LuvStack, idx: i32) -> u32 {
    let mut flags = 0;
    match s.type_at(idx) {
        t if t <= 0 => {}
        3 => flags = s.to_integer(idx) as u32,
        5 => {
            for (name, flag) in [(c"reuseaddr", 4), (c"reuseport", 64)] {
                s.get_field(idx, name);
                if s.to_bool(-1) {
                    flags |= flag;
                }
                s.set_top(-2);
            }
        }
        _ => s.arg_error(idx, c"expected integer or table"),
    }
    flags
}

fn luv_udp_open(s: LuvStack) -> i32 {
    let sock = s.check_integer(2) as i32;
    let flags = parse_udp_open_flags(s, 3);
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_open_ex(raw, sock, flags)
    };
    s.push_result(status)
}

fn parse_udp_bind_flags(s: LuvStack, idx: i32) -> u32 {
    let mut flags = 0u32;
    if s.get_top() >= idx && s.type_at(idx) == 5 {
        for (name, flag) in [
            (c"reuseaddr", 4),
            (c"ipv6only", 1),
            (c"linux_recverr", 32),
            (c"reuseport", 64),
        ] {
            s.get_field(idx, name);
            if s.to_bool(-1) {
                flags |= flag;
            }
            s.set_top(-2);
        }
    }
    flags
}

fn luv_udp_bind(s: LuvStack) -> i32 {
    let port = s.check_integer(3) as i32;
    let flags = parse_udp_bind_flags(s, 4);
    let mut addr = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    // SAFETY: `s.raw()` is a live Lua state; `check_address` initializes `addr`.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let host = super::check_address_string(s.raw(), 2);
        check_address(s.raw(), host, port, addr.as_mut_ptr());
        libuv::uv_udp_bind(raw, addr.as_ptr().cast(), flags)
    };
    s.push_result(status)
}

fn luv_udp_connect(s: LuvStack) -> i32 {
    let mut addr = MaybeUninit::zeroed();
    let top = s.get_top();
    // SAFETY: `s.raw()` is a live Lua state; `destination` initializes `addr` when non-null.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_connect(raw, destination(s, &mut addr, 2, 3, top))
    };
    s.push_result(status)
}

fn luv_udp_getsockname(s: LuvStack) -> i32 {
    let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    let mut len = size_of::<libc::sockaddr_storage>() as i32;
    // SAFETY: `s.raw()` is a live Lua state and `storage` is writable for `uv_udp_getsockname`.
    unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let ret = libuv::uv_udp_getsockname(raw, storage.as_mut_ptr().cast(), &mut len);
        if ret < 0 {
            return s.push_error(ret);
        }
        push_sockaddr(s.raw(), storage.assume_init_ref())
    }
}

fn luv_udp_getpeername(s: LuvStack) -> i32 {
    let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    let mut len = size_of::<libc::sockaddr_storage>() as i32;
    // SAFETY: `s.raw()` is a live Lua state and `storage` is writable for `uv_udp_getpeername`.
    unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let ret = libuv::uv_udp_getpeername(raw, storage.as_mut_ptr().cast(), &mut len);
        if ret < 0 {
            return s.push_error(ret);
        }
        push_sockaddr(s.raw(), storage.assume_init_ref())
    }
}

fn membership(s: LuvStack, index: i32) -> i32 {
    s.check_option(index, &[c"leave", c"join"])
}

fn interface_address(s: LuvStack) -> *const u8 {
    if s.is_string(3) {
        // SAFETY: Index 3 is a Lua string rooted on the caller's stack.
        unsafe { super::check_address_string(s.raw(), 3) }
    } else {
        if s.type_at(3) != 0 {
            s.arg_error(3, c"expected string or nil");
        }
        ptr::null()
    }
}

fn luv_udp_set_membership(s: LuvStack) -> i32 {
    let iaddr = interface_address(s);
    let membership = membership(s, 4);
    // SAFETY: `s.raw()` is a live Lua state and `maddr`/`iaddr` are NUL-terminated or null.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let maddr = super::check_address_string(s.raw(), 2);
        libuv::uv_udp_set_membership(raw, maddr.cast(), iaddr.cast(), membership)
    };
    s.push_result(status)
}

fn luv_udp_set_source_membership(s: LuvStack) -> i32 {
    let iaddr = interface_address(s);
    let membership = membership(s, 5);
    // SAFETY: `s.raw()` is a live Lua state and all address pointers are NUL-terminated or null.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let maddr = super::check_address_string(s.raw(), 2);
        let saddr = super::check_address_string(s.raw(), 4);
        libuv::uv_udp_set_source_membership(
            raw,
            maddr.cast(),
            iaddr.cast(),
            saddr.cast(),
            membership,
        )
    };
    s.push_result(status)
}

fn luv_udp_set_multicast_loop(s: LuvStack) -> i32 {
    s.check_type(2, 1);
    let on = i32::from(s.to_bool(2));
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_set_multicast_loop(raw, on)
    };
    s.push_result(status)
}

fn luv_udp_set_multicast_ttl(s: LuvStack) -> i32 {
    let ttl = s.check_integer(2) as i32;
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_set_multicast_ttl(raw, ttl)
    };
    s.push_result(status)
}

fn luv_udp_set_multicast_interface(s: LuvStack) -> i32 {
    // SAFETY: `s.raw()` is a live Lua state and `iface` is a NUL-terminated Lua string.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let iface = super::check_address_string(s.raw(), 2);
        libuv::uv_udp_set_multicast_interface(raw, iface.cast())
    };
    s.push_result(status)
}

fn luv_udp_set_broadcast(s: LuvStack) -> i32 {
    s.check_type(2, 1);
    let on = i32::from(s.to_bool(2));
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_set_broadcast(raw, on)
    };
    s.push_result(status)
}

fn luv_udp_set_ttl(s: LuvStack) -> i32 {
    let ttl = s.check_number(2) as i32;
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_set_ttl(raw, ttl)
    };
    s.push_result(status)
}

fn destination(
    s: LuvStack,
    out: &mut MaybeUninit<libc::sockaddr_storage>,
    host_index: i32,
    port_index: i32,
    input_top: i32,
) -> *const c_void {
    let argument_type = |index| {
        if index > input_top {
            -1
        } else {
            s.type_at(index)
        }
    };
    let host_type = argument_type(host_index);
    let port_type = argument_type(port_index);
    if host_type == 0 && port_type == 0 {
        return ptr::null();
    }
    if host_type == 4 && port_type == 3 {
        let port = s.to_integer(port_index) as i32;
        // SAFETY: Host is a Lua string and `out` is writable address storage.
        unsafe {
            let host = super::check_address_string(s.raw(), host_index);
            check_address(s.raw(), host, port, out.as_mut_ptr());
        }
        return out.as_ptr().cast();
    }
    if host_type == 0 || port_type == 0 {
        s.arg_error(
            if host_type == 0 {
                port_index
            } else {
                host_index
            },
            c"Both host and port must be nil if one is nil",
        );
    }
    if host_type != 4 {
        s.arg_error(host_index, c"Host must be string or nil");
    } else {
        s.arg_error(port_index, c"Port must be number or nil");
    }
}

fn luv_udp_send(s: LuvStack) -> i32 {
    let mut addr = MaybeUninit::zeroed();
    let addr_ptr = destination(s, &mut addr, 3, 4, s.get_top());
    let callback = s.type_at(5) > 0;
    if callback {
        s.check_callable(5);
    }
    // SAFETY: Lua owns the live handle, address arguments and descriptor storage.
    // The new request keeps all payload strings alive through native completion.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let buffers = stream::buffers(s.raw(), 2);
        let reference = if callback {
            req::continuation(s.raw(), 5)
        } else {
            super::NOREF
        };
        let ctx = (*handle::data(raw)).ctx;
        let native = req::alloc(s.raw(), ctx, ReqKind::UdpSend, reference);
        buffers.retain(s.raw(), req::data(native));
        let status = libuv::uv_udp_send(
            native,
            raw,
            buffers.descriptors.cast(),
            buffers.count,
            addr_ptr,
            Some(udp_send_cb),
        );
        if status < 0 {
            req::cleanup(s.raw(), req::detach(native));
            s.set_top(-2);
            return s.push_error(status);
        }
        status
    };
    s.push_integer(status as isize);
    1
}

fn luv_udp_try_send(s: LuvStack) -> i32 {
    let top = s.get_top();
    let mut addr = MaybeUninit::zeroed();
    // SAFETY: The synchronous call uses the checked handle and Lua-rooted bytes.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let buffers = stream::buffers(s.raw(), 2);
        let addr_ptr = destination(s, &mut addr, 3, 4, top);
        libuv::uv_udp_try_send(raw, buffers.descriptors.cast(), buffers.count, addr_ptr)
    };
    s.push_result(status)
}

unsafe fn batch_storage<T>(l: *mut State, count: usize) -> *mut T {
    // SAFETY: The caller bounds the element count and Lua supplies aligned userdata.
    unsafe { luajit::lua_newuserdata(l, count * size_of::<T>()).cast() }
}

fn batch_message(
    s: LuvStack,
    row: i32,
    roots: i32,
    address: &mut MaybeUninit<libc::sockaddr_storage>,
) -> (stream::Buffers, *mut c_void) {
    s.raw_geti(2, row);
    let element = s.get_top();
    s.get_field(element, c"data");
    let datum = element + 1;
    // SAFETY: `s.raw()` is a live Lua state; `stream::buffers` anchors descriptors on the stack.
    let buffers = unsafe { stream::buffers(s.raw(), -1) };
    let top = s.get_top();
    s.create_table(top - datum + 1, 0);
    for index in datum..=top {
        s.push_value(index);
        s.raw_seti(-2, index - datum + 1);
    }
    s.raw_seti(roots, row);
    s.set_top(element);

    s.get_field(element, c"addr");
    let out = if s.type_at(-1) == 0 {
        ptr::null_mut()
    } else {
        let addr = s.get_top();
        s.get_field(addr, c"ip");
        s.get_field(addr, c"port");
        destination(s, address, -2, -1, addr + 2).cast_mut()
    };
    s.set_top(element - 1);
    (buffers, out)
}

fn parse_try_send2_flags(s: LuvStack, idx: i32) -> u32 {
    match s.type_at(idx) {
        -1 | 0 | 5 => 0,
        3 => s.to_integer(idx) as u32,
        _ => s.arg_error(idx, c"expected nil, integer, or table"),
    }
}

fn luv_udp_try_send2(s: LuvStack) -> i32 {
    s.check_type(2, 5);
    let count = s.obj_len(2);
    if count > i32::MAX as usize {
        s.raise_error("Failed to allocate addrs");
    }
    let flags = parse_try_send2_flags(s, 3);
    // SAFETY: Lua keeps the address, descriptor and count arrays live until
    // the synchronous libuv call returns. Each row initializes one slot.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        let addresses = batch_storage::<MaybeUninit<libc::sockaddr_storage>>(s.raw(), count);
        let address_ptrs = batch_storage::<*mut c_void>(s.raw(), count);
        let buffer_counts = batch_storage::<u32>(s.raw(), count);
        let buffers = batch_storage::<*mut c_void>(s.raw(), count);
        s.create_table(count as i32, 0);
        let roots = s.get_top();

        for slot in 0..count {
            let (data, addr) =
                batch_message(s, (slot + 1) as i32, roots, &mut *addresses.add(slot));
            address_ptrs.add(slot).write(addr);
            buffer_counts.add(slot).write(data.count);
            buffers.add(slot).write(data.descriptors.cast_mut().cast());
        }
        libuv::uv_udp_try_send2(
            raw,
            count as u32,
            buffers,
            buffer_counts,
            address_ptrs,
            flags,
        )
    };
    s.push_result(status)
}

fn luv_udp_recv_start(s: LuvStack) -> i32 {
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        handle::set_callback(s.raw(), handle::data(raw), CallbackSlot::Event, 2);
        libuv::uv_udp_recv_start(raw, udp_alloc_cb, udp_recv_cb)
    };
    s.push_result(status)
}

fn luv_udp_recv_stop(s: LuvStack) -> i32 {
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_recv_stop(raw)
    };
    s.push_result(status)
}

fn luv_udp_get_send_queue_size(s: LuvStack) -> i32 {
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let size = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_get_send_queue_size(raw)
    };
    s.push_integer(size as isize);
    1
}

fn luv_udp_get_send_queue_count(s: LuvStack) -> i32 {
    // SAFETY: `handle::check_kind` validates the live `uv_udp_t` handle.
    let count = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Udp);
        libuv::uv_udp_get_send_queue_count(raw)
    };
    s.push_integer(count as isize);
    1
}

#[cfg(test)]
mod udp_safe_tests {
    use super::{
        UDP_MMSG_CHUNK, UDP_PARTIAL, UDP_RECVMMSG, libc, size_of, sockaddr_copy_len,
        udp_init_flags, udp_mmsg_alloc_len, udp_recv_should_free_buf,
    };

    #[test]
    fn sockaddr_copy_len_and_recv_free_flag_match_contract() {
        assert_eq!(
            sockaddr_copy_len(libc::AF_INET6),
            size_of::<libc::sockaddr_in6>()
        );
        assert_eq!(
            sockaddr_copy_len(libc::AF_INET),
            size_of::<libc::sockaddr_in>()
        );
        assert!(udp_recv_should_free_buf(0));
        assert!(udp_recv_should_free_buf(UDP_PARTIAL));
        assert!(!udp_recv_should_free_buf(UDP_MMSG_CHUNK));
        assert!(!udp_recv_should_free_buf(UDP_PARTIAL | UDP_MMSG_CHUNK));
    }

    #[test]
    fn udp_init_flags_and_mmsg_alloc_len_match_contract() {
        assert_eq!(udp_init_flags(2, 1), 2);
        assert_eq!(udp_init_flags(2, 4), 2 | UDP_RECVMMSG);
        assert_eq!(udp_mmsg_alloc_len(2), 128 * 1024);
        assert_eq!(udp_mmsg_alloc_len(usize::MAX), usize::MAX);
    }
}
