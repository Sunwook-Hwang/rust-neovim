//! Rust `luv` UDP handle (`uv_udp`).

use super::posix as libc;
use core::ffi::{CStr, c_void};
use core::mem::{MaybeUninit, size_of};
use core::ptr;

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

use super::tcp::{check_address, push_sockaddr};
use super::{
    CallbackSlot, HandleKind, Method, ReqKind, context, error, handle, push_status, req, result,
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

#[repr(C)]
struct UvBuf {
    base: *mut u8,
    len: usize,
}

pub(super) const FUNCTIONS: &[Method] = &[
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

const METHODS: &[Method] = &[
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
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        handle::register_metatable(l, HandleKind::Udp, METHODS);
        super::register_functions(l, FUNCTIONS);
    }
}

unsafe extern "C" fn udp_alloc_cb(raw: *mut c_void, suggested: usize, buf: *mut c_void) {
    // SAFETY: `buf` points to a writable `uv_buf_t`; allocated with `libc::malloc` and freed in `udp_recv_cb`.
    unsafe {
        let len = if libuv::uv_udp_using_recvmmsg(raw) != 0 {
            let data = handle::data(raw);
            let count = (*data).extra.addr();
            (64 * 1024_usize).saturating_mul(count)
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

unsafe extern "C-unwind" fn luv_new_udp(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        luajit::lua_settop(l, 1);
        let mut mmsgs = 1;
        let mut flags = match luajit::lua_type(l, 1) {
            0 => 0,
            3 | 4 if luajit::lua_isnumber(l, 1) != 0 => luajit::lua_tointeger(l, 1) as u32,
            4 => {
                let name = luajit::lua_tolstring(l, 1, ptr::null_mut());
                super::dns::af_string_to_num(CStr::from_ptr(name.cast()).to_bytes()) as u32
            }
            5 => {
                luajit::lua_getfield(l, 1, c"family".as_ptr().cast());
                let family = if luajit::lua_isnumber(l, -1) != 0 {
                    luajit::lua_tointeger(l, -1) as u32 & 0xff
                } else if luajit::lua_type(l, -1) == 4 {
                    let name = luajit::lua_tolstring(l, -1, ptr::null_mut());
                    super::dns::af_string_to_num(CStr::from_ptr(name.cast()).to_bytes()) as u32
                } else if luajit::lua_type(l, -1) == 0 {
                    0
                } else {
                    return luajit::luaL_argerror(
                        l,
                        1,
                        c"family must be string or integer if set".as_ptr().cast(),
                    );
                };
                luajit::lua_settop(l, -2);
                luajit::lua_getfield(l, 1, c"mmsgs".as_ptr().cast());
                if luajit::lua_isnumber(l, -1) != 0 {
                    mmsgs = luajit::lua_tonumber(l, -1) as i32;
                } else if luajit::lua_type(l, -1) != 0 {
                    return luajit::luaL_argerror(
                        l,
                        1,
                        c"mmsgs must be integer if set".as_ptr().cast(),
                    );
                }
                luajit::lua_settop(l, -2);
                family
            }
            _ => {
                return luajit::luaL_argerror(
                    l,
                    1,
                    c"expected table, string, or integer".as_ptr().cast(),
                );
            }
        };
        if mmsgs > 1 {
            flags |= UDP_RECVMMSG;
        }

        let raw = handle::alloc(l, HandleKind::Udp);
        let ret = libuv::uv_udp_init_ex((*ctx).loop_, raw, flags);
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        let data = handle::setup(l, ctx, raw, HandleKind::Udp);
        (*data).extra = ptr::without_provenance_mut(mmsgs as usize);
        1
    }
}

unsafe extern "C-unwind" fn luv_udp_open(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let sock = luajit::luaL_checkinteger(l, 2) as i32;
        let mut flags = 0;
        match luajit::lua_type(l, 3) {
            t if t <= 0 => {}
            3 => flags = luajit::lua_tointeger(l, 3) as u32,
            5 => {
                for (name, flag) in [(c"reuseaddr", 4), (c"reuseport", 64)] {
                    luajit::lua_getfield(l, 3, name.as_ptr().cast());
                    if luajit::lua_toboolean(l, -1) != 0 {
                        flags |= flag;
                    }
                    luajit::lua_settop(l, -2);
                }
            }
            _ => return luajit::luaL_argerror(l, 3, c"expected integer or table".as_ptr().cast()),
        }
        result(l, libuv::uv_udp_open_ex(raw, sock, flags))
    }
}

unsafe extern "C-unwind" fn luv_udp_bind(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let host = super::check_address_string(l, 2);
        let port = luajit::luaL_checkinteger(l, 3) as i32;
        let mut addr = MaybeUninit::<libc::sockaddr_storage>::zeroed();
        check_address(l, host, port, addr.as_mut_ptr());
        let mut flags = 0u32;
        if luajit::lua_gettop(l) >= 4 && luajit::lua_type(l, 4) == 5 {
            for (name, flag) in [
                (c"reuseaddr", 4),
                (c"ipv6only", 1),
                (c"linux_recverr", 32),
                (c"reuseport", 64),
            ] {
                luajit::lua_getfield(l, 4, name.as_ptr().cast());
                if luajit::lua_toboolean(l, -1) != 0 {
                    flags |= flag;
                }
                luajit::lua_settop(l, -2);
            }
        }
        result(l, libuv::uv_udp_bind(raw, addr.as_ptr().cast(), flags))
    }
}

unsafe extern "C-unwind" fn luv_udp_connect(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let mut addr = MaybeUninit::zeroed();
        let top = luajit::lua_gettop(l);
        result(
            l,
            libuv::uv_udp_connect(raw, destination(l, &mut addr, 2, 3, top)),
        )
    }
}

unsafe extern "C-unwind" fn luv_udp_getsockname(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
        let mut len = size_of::<libc::sockaddr_storage>() as i32;
        let ret = libuv::uv_udp_getsockname(raw, storage.as_mut_ptr().cast(), &mut len);
        if ret < 0 {
            return error(l, ret);
        }
        push_sockaddr(l, storage.assume_init_ref())
    }
}

unsafe extern "C-unwind" fn luv_udp_getpeername(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
        let mut len = size_of::<libc::sockaddr_storage>() as i32;
        let ret = libuv::uv_udp_getpeername(raw, storage.as_mut_ptr().cast(), &mut len);
        if ret < 0 {
            return error(l, ret);
        }
        push_sockaddr(l, storage.assume_init_ref())
    }
}

unsafe fn membership(l: *mut State, index: i32) -> i32 {
    // SAFETY: The caller supplies a live Lua state and the option list is terminated.
    unsafe {
        let options = [
            c"leave".as_ptr().cast(),
            c"join".as_ptr().cast(),
            ptr::null(),
        ];
        luajit::luaL_checkoption(l, index, ptr::null(), options.as_ptr())
    }
}

unsafe fn interface_address(l: *mut State) -> *const u8 {
    // SAFETY: Index 3 is the common second address argument; Lua roots the string.
    unsafe {
        if luajit::lua_isstring(l, 3) != 0 {
            super::check_address_string(l, 3)
        } else {
            if luajit::lua_type(l, 3) != 0 {
                luajit::luaL_argerror(l, 3, c"expected string or nil".as_ptr().cast());
            }
            ptr::null()
        }
    }
}

unsafe extern "C-unwind" fn luv_udp_set_membership(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let maddr = super::check_address_string(l, 2);
        let iaddr = interface_address(l);
        let membership = membership(l, 4);
        result(
            l,
            libuv::uv_udp_set_membership(raw, maddr.cast(), iaddr.cast(), membership),
        )
    }
}

unsafe extern "C-unwind" fn luv_udp_set_source_membership(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let maddr = super::check_address_string(l, 2);
        let iaddr = interface_address(l);
        let saddr = super::check_address_string(l, 4);
        let membership = membership(l, 5);
        result(
            l,
            libuv::uv_udp_set_source_membership(
                raw,
                maddr.cast(),
                iaddr.cast(),
                saddr.cast(),
                membership,
            ),
        )
    }
}

unsafe extern "C-unwind" fn luv_udp_set_multicast_loop(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        luajit::luaL_checktype(l, 2, 1);
        result(
            l,
            libuv::uv_udp_set_multicast_loop(raw, luajit::lua_toboolean(l, 2)),
        )
    }
}

unsafe extern "C-unwind" fn luv_udp_set_multicast_ttl(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let ttl = luajit::luaL_checkinteger(l, 2) as i32;
        result(l, libuv::uv_udp_set_multicast_ttl(raw, ttl))
    }
}

unsafe extern "C-unwind" fn luv_udp_set_multicast_interface(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let iface = super::check_address_string(l, 2);
        result(l, libuv::uv_udp_set_multicast_interface(raw, iface.cast()))
    }
}

unsafe extern "C-unwind" fn luv_udp_set_broadcast(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        luajit::luaL_checktype(l, 2, 1);
        result(
            l,
            libuv::uv_udp_set_broadcast(raw, luajit::lua_toboolean(l, 2)),
        )
    }
}

unsafe extern "C-unwind" fn luv_udp_set_ttl(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let ttl = luajit::luaL_checknumber(l, 2) as i32;
        result(l, libuv::uv_udp_set_ttl(raw, ttl))
    }
}

unsafe fn destination(
    l: *mut State,
    out: &mut MaybeUninit<libc::sockaddr_storage>,
    host_index: i32,
    port_index: i32,
    input_top: i32,
) -> *const c_void {
    // SAFETY: Host and port are Lua arguments; the caller owns address storage.
    unsafe {
        let argument_type = |index| {
            if index > input_top {
                -1
            } else {
                luajit::lua_type(l, index)
            }
        };
        let host_type = argument_type(host_index);
        let port_type = argument_type(port_index);
        if host_type == 0 && port_type == 0 {
            return ptr::null();
        }
        if host_type == 4 && port_type == 3 {
            let host = super::check_address_string(l, host_index);
            let port = luajit::lua_tointeger(l, port_index) as i32;
            check_address(l, host, port, out.as_mut_ptr());
            return out.as_ptr().cast();
        }
        if host_type == 0 || port_type == 0 {
            luajit::luaL_argerror(
                l,
                if host_type == 0 {
                    port_index
                } else {
                    host_index
                },
                c"Both host and port must be nil if one is nil"
                    .as_ptr()
                    .cast(),
            );
        }
        if host_type != 4 {
            luajit::luaL_argerror(l, host_index, c"Host must be string or nil".as_ptr().cast());
        } else {
            luajit::luaL_argerror(l, port_index, c"Port must be number or nil".as_ptr().cast());
        }
        ptr::null()
    }
}

unsafe extern "C-unwind" fn luv_udp_send(l: *mut State) -> i32 {
    // SAFETY: Lua owns the live handle, address arguments and descriptor storage.
    // The new request keeps all payload strings alive through native completion.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let mut addr = MaybeUninit::zeroed();
        let addr_ptr = destination(l, &mut addr, 3, 4, luajit::lua_gettop(l));
        let callback = luajit::lua_type(l, 5) > 0;
        if callback {
            super::check_callable(l, 5);
        }
        let buffers = stream::buffers(l, 2);
        let reference = if callback {
            req::continuation(l, 5)
        } else {
            super::NOREF
        };
        let ctx = (*handle::data(raw)).ctx;
        let native = req::alloc(l, ctx, ReqKind::UdpSend, reference);
        buffers.retain(l, req::data(native));
        let status = libuv::uv_udp_send(
            native,
            raw,
            buffers.descriptors.cast(),
            buffers.count,
            addr_ptr,
            Some(udp_send_cb),
        );
        if status < 0 {
            req::cleanup(l, req::detach(native));
            luajit::lua_settop(l, -2);
            return error(l, status);
        }
        luajit::lua_pushinteger(l, status as isize);
    }
    1
}

unsafe extern "C-unwind" fn luv_udp_try_send(l: *mut State) -> i32 {
    // SAFETY: The synchronous call uses the checked handle and Lua-rooted bytes.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        let top = luajit::lua_gettop(l);
        let buffers = stream::buffers(l, 2);
        let mut addr = MaybeUninit::zeroed();
        let addr_ptr = destination(l, &mut addr, 3, 4, top);
        result(
            l,
            libuv::uv_udp_try_send(raw, buffers.descriptors.cast(), buffers.count, addr_ptr),
        )
    }
}

unsafe fn batch_storage<T>(l: *mut State, count: usize) -> *mut T {
    // SAFETY: The caller bounds the element count and Lua supplies aligned userdata.
    unsafe { luajit::lua_newuserdata(l, count * size_of::<T>()).cast() }
}

unsafe fn batch_message(
    l: *mut State,
    row: i32,
    roots: i32,
    address: &mut MaybeUninit<libc::sockaddr_storage>,
) -> (stream::Buffers, *mut c_void) {
    // SAFETY: Lua owns the datagram and buffer values. The supplied storage
    // lives through the call, and roots keeps descriptors and bytes live.
    unsafe {
        luajit::lua_rawgeti(l, 2, row);
        let element = luajit::lua_gettop(l);
        luajit::lua_getfield(l, element, c"data".as_ptr().cast());
        let datum = element + 1;
        let buffers = stream::buffers(l, -1);
        let top = luajit::lua_gettop(l);
        luajit::lua_createtable(l, top - datum + 1, 0);
        for index in datum..=top {
            luajit::lua_pushvalue(l, index);
            luajit::lua_rawseti(l, -2, index - datum + 1);
        }
        luajit::lua_rawseti(l, roots, row);
        luajit::lua_settop(l, element);

        luajit::lua_getfield(l, element, c"addr".as_ptr().cast());
        let out = if luajit::lua_type(l, -1) == 0 {
            ptr::null_mut()
        } else {
            let addr = luajit::lua_gettop(l);
            luajit::lua_getfield(l, addr, c"ip".as_ptr().cast());
            luajit::lua_getfield(l, addr, c"port".as_ptr().cast());
            destination(l, address, -2, -1, addr + 2).cast_mut()
        };
        luajit::lua_settop(l, element - 1);
        (buffers, out)
    }
}

unsafe extern "C-unwind" fn luv_udp_try_send2(l: *mut State) -> i32 {
    // SAFETY: Lua keeps the address, descriptor and count arrays live until
    // the synchronous libuv call returns. Each row initializes one slot.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        luajit::luaL_checktype(l, 2, 5);
        let count = luajit::lua_objlen(l, 2);
        if count > i32::MAX as usize {
            return luajit::luaL_error(l, c"Failed to allocate addrs".as_ptr().cast());
        }
        let flags = match luajit::lua_type(l, 3) {
            -1 | 0 | 5 => 0,
            3 => luajit::lua_tointeger(l, 3) as u32,
            _ => {
                return luajit::luaL_argerror(
                    l,
                    3,
                    c"expected nil, integer, or table".as_ptr().cast(),
                );
            }
        };

        let addresses = batch_storage::<MaybeUninit<libc::sockaddr_storage>>(l, count);
        let address_ptrs = batch_storage::<*mut c_void>(l, count);
        let buffer_counts = batch_storage::<u32>(l, count);
        let buffers = batch_storage::<*mut c_void>(l, count);
        luajit::lua_createtable(l, count as i32, 0);
        let roots = luajit::lua_gettop(l);

        for slot in 0..count {
            let (data, addr) =
                batch_message(l, (slot + 1) as i32, roots, &mut *addresses.add(slot));
            address_ptrs.add(slot).write(addr);
            buffer_counts.add(slot).write(data.count);
            buffers.add(slot).write(data.descriptors.cast_mut().cast());
        }
        result(
            l,
            libuv::uv_udp_try_send2(
                raw,
                count as u32,
                buffers,
                buffer_counts,
                address_ptrs,
                flags,
            ),
        )
    }
}

unsafe extern "C-unwind" fn luv_udp_recv_start(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        handle::set_callback(l, handle::data(raw), CallbackSlot::Event, 2);
        result(l, libuv::uv_udp_recv_start(raw, udp_alloc_cb, udp_recv_cb))
    }
}

unsafe extern "C-unwind" fn luv_udp_recv_stop(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        result(l, libuv::uv_udp_recv_stop(raw))
    }
}

unsafe extern "C-unwind" fn luv_udp_get_send_queue_size(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        luajit::lua_pushinteger(l, libuv::uv_udp_get_send_queue_size(raw) as isize);
        1
    }
}

unsafe extern "C-unwind" fn luv_udp_get_send_queue_count(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Udp);
        luajit::lua_pushinteger(l, libuv::uv_udp_get_send_queue_count(raw) as isize);
        1
    }
}

#[cfg(test)]
mod udp_safe_tests {
    use super::{
        UDP_MMSG_CHUNK, UDP_PARTIAL, libc, size_of, sockaddr_copy_len, udp_recv_should_free_buf,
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
}
