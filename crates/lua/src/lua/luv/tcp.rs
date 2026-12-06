//! Rust `luv` TCP handle (`uv_tcp`), inheriting `uv_stream` and `uv_handle`.

use super::posix as libc;
use core::ffi::{CStr, c_void};
use core::mem::{MaybeUninit, size_of};
use core::ptr;

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

use super::{
    CallbackSlot, HandleKind, Method, ReqKind, context, error, handle, req, result, stream,
};

pub(super) const FUNCTIONS: &[Method] = &[
    (c"new_tcp", luv_new_tcp),
    (c"tcp_open", luv_tcp_open),
    (c"tcp_nodelay", luv_tcp_nodelay),
    (c"tcp_keepalive", luv_tcp_keepalive),
    (c"tcp_simultaneous_accepts", luv_tcp_simultaneous_accepts),
    (c"tcp_bind", luv_tcp_bind),
    (c"tcp_getsockname", luv_tcp_getsockname),
    (c"tcp_getpeername", luv_tcp_getpeername),
    (c"tcp_connect", luv_tcp_connect),
    (c"tcp_close_reset", luv_tcp_close_reset),
    (c"tcp_write_queue_size", luv_tcp_write_queue_size),
    (c"socketpair", luv_socketpair),
];

const METHODS: &[Method] = &[
    (c"open", luv_tcp_open),
    (c"nodelay", luv_tcp_nodelay),
    (c"keepalive", luv_tcp_keepalive),
    (c"simultaneous_accepts", luv_tcp_simultaneous_accepts),
    (c"bind", luv_tcp_bind),
    (c"getsockname", luv_tcp_getsockname),
    (c"getpeername", luv_tcp_getpeername),
    (c"connect", luv_tcp_connect),
    (c"close_reset", luv_tcp_close_reset),
    (c"write_queue_size", luv_tcp_write_queue_size),
];

/// Register `uv_tcp` metatable (inheriting `uv_stream` + `uv_handle`) and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        stream::register_metatable(l, HandleKind::Tcp, METHODS);
        super::register_functions(l, FUNCTIONS);
    }
}

/// Parse an IPv4 or IPv6 address + port into a `libc::sockaddr_storage`.
#[inline(never)]
pub(super) unsafe fn parse_sockaddr(
    ip: *const core::ffi::c_char,
    port: i32,
    out: *mut libc::sockaddr_storage,
) -> i32 {
    // SAFETY: `out` is writable `sockaddr_storage` (large enough for both `sockaddr_in` and `sockaddr_in6`).
    unsafe {
        let mut ret = libuv::uv_ip4_addr(ip, port, out.cast());
        if ret < 0 {
            ret = libuv::uv_ip6_addr(ip, port, out.cast());
        }
        ret
    }
}

#[inline(never)]
pub(super) unsafe fn check_address(
    l: *mut State,
    host: *const u8,
    port: i32,
    out: *mut libc::sockaddr_storage,
) {
    // SAFETY: host is a Lua C string and out points to writable address storage.
    unsafe {
        if parse_sockaddr(host.cast(), port, out) < 0 {
            luajit::luaL_error(
                l,
                c"Invalid IP address or port [%s:%d]".as_ptr().cast(),
                host,
                port,
            );
        }
    }
}

/// Push a Lua `{ ip = ..., family = "inet"|"inet6", port = ... }` table from `sockaddr_storage`.
#[inline(never)]
pub(super) unsafe fn push_sockaddr(l: *mut State, storage: &libc::sockaddr_storage) -> i32 {
    let mut ip_buf = [0u8; 64];
    // SAFETY: `storage` was populated by `uv_*_getsockname`/`getpeername` or `uv_udp_recv_cb`.
    unsafe {
        let family = i32::from(storage.ss_family);
        let (fam_name, port, status): (&CStr, u16, i32) = if family == libc::AF_INET {
            let sin = &*(storage as *const libc::sockaddr_storage).cast::<libc::sockaddr_in>();
            let st = libuv::uv_ip4_name(
                (sin as *const libc::sockaddr_in).cast(),
                ip_buf.as_mut_ptr().cast(),
                ip_buf.len(),
            );
            (c"inet", u16::from_be(sin.sin_port), st)
        } else if family == libc::AF_INET6 {
            let sin6 = &*(storage as *const libc::sockaddr_storage).cast::<libc::sockaddr_in6>();
            let st = libuv::uv_ip6_name(
                (sin6 as *const libc::sockaddr_in6).cast(),
                ip_buf.as_mut_ptr().cast(),
                ip_buf.len(),
            );
            (c"inet6", u16::from_be(sin6.sin6_port), st)
        } else {
            return error(l, -libc::EAFNOSUPPORT);
        };
        if status < 0 {
            return error(l, status);
        }
        luajit::lua_createtable(l, 0, 3);
        luajit::lua_pushstring(l, ip_buf.as_ptr());
        luajit::lua_setfield(l, -2, c"ip".as_ptr().cast());
        luajit::lua_pushstring(l, fam_name.as_ptr().cast());
        luajit::lua_setfield(l, -2, c"family".as_ptr().cast());
        luajit::lua_pushinteger(l, port as isize);
        luajit::lua_setfield(l, -2, c"port".as_ptr().cast());
        1
    }
}

fn parse_af_flags(l: *mut State, idx: i32) -> Option<u32> {
    // SAFETY: The live Lua stack provides a terminated string for a validated string argument.
    unsafe {
        let kind = luajit::lua_type(l, idx);
        if kind <= super::NIL {
            return None;
        }
        if luajit::lua_isnumber(l, idx) != 0 {
            return Some(luajit::lua_tointeger(l, idx) as u32);
        }
        if kind != super::STRING {
            luajit::luaL_argerror(l, idx, c"expected string or integer".as_ptr().cast());
            return None;
        }

        let name = luajit::lua_tolstring(l, idx, ptr::null_mut());
        let Some(family) = parse_address_family(CStr::from_ptr(name.cast()).to_bytes()) else {
            let message = luajit::lua_pushfstring(
                l,
                c"invalid or unknown address family: '%s'".as_ptr().cast(),
                name,
            );
            luajit::luaL_argerror(l, idx, message);
            return Some(libc::AF_UNSPEC as u32);
        };
        Some(family as u32)
    }
}

unsafe extern "C-unwind" fn luv_new_tcp(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let flags = parse_af_flags(l, 1);
        let raw = handle::alloc(l, HandleKind::Tcp);
        let ret = match flags {
            Some(f) => libuv::uv_tcp_init_ex((*ctx).loop_, raw, f),
            None => libuv::uv_tcp_init((*ctx).loop_, raw),
        };
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        handle::setup(l, ctx, raw, HandleKind::Tcp);
        1
    }
}

unsafe extern "C-unwind" fn luv_tcp_open(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        let sock = luajit::luaL_checkinteger(l, 2) as i32;
        result(l, libuv::uv_tcp_open(raw, sock))
    }
}

unsafe extern "C-unwind" fn luv_tcp_nodelay(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        luajit::luaL_checktype(l, 2, 1); // LUA_TBOOLEAN
        let enable = luajit::lua_toboolean(l, 2);
        result(l, libuv::uv_tcp_nodelay(raw, enable))
    }
}

unsafe extern "C-unwind" fn luv_tcp_keepalive(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        luajit::luaL_checktype(l, 2, 1); // LUA_TBOOLEAN
        let enable = luajit::lua_toboolean(l, 2);
        let delay = if enable != 0 && luajit::lua_gettop(l) >= 3 && luajit::lua_type(l, 3) > 0 {
            luajit::luaL_checkinteger(l, 3) as u32
        } else {
            0
        };
        result(l, libuv::uv_tcp_keepalive(raw, enable, delay))
    }
}

unsafe extern "C-unwind" fn luv_tcp_simultaneous_accepts(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        luajit::luaL_checktype(l, 2, 1);
        let enable = luajit::lua_toboolean(l, 2);
        result(l, libuv::uv_tcp_simultaneous_accepts(raw, enable))
    }
}

unsafe extern "C-unwind" fn luv_tcp_bind(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        let host = super::check_address_string(l, 2);
        let port = luajit::luaL_checkinteger(l, 3) as i32;
        let mut addr = MaybeUninit::<libc::sockaddr_storage>::zeroed();
        check_address(l, host, port, addr.as_mut_ptr());
        let mut flags = 0u32;
        if luajit::lua_gettop(l) >= 4 && luajit::lua_type(l, 4) == 5 {
            luajit::lua_getfield(l, 4, c"ipv6only".as_ptr().cast());
            if luajit::lua_toboolean(l, -1) != 0 {
                flags |= 1; // UV_TCP_IPV6ONLY
            }
            luajit::lua_settop(l, -2);
        }
        result(l, libuv::uv_tcp_bind(raw, addr.as_ptr().cast(), flags))
    }
}

unsafe extern "C-unwind" fn luv_tcp_getsockname(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
        let mut len = size_of::<libc::sockaddr_storage>() as i32;
        let ret = libuv::uv_tcp_getsockname(raw, storage.as_mut_ptr().cast(), &mut len);
        if ret < 0 {
            return error(l, ret);
        }
        push_sockaddr(l, storage.assume_init_ref())
    }
}

unsafe extern "C-unwind" fn luv_tcp_getpeername(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
        let mut len = size_of::<libc::sockaddr_storage>() as i32;
        let ret = libuv::uv_tcp_getpeername(raw, storage.as_mut_ptr().cast(), &mut len);
        if ret < 0 {
            return error(l, ret);
        }
        push_sockaddr(l, storage.assume_init_ref())
    }
}

unsafe extern "C" fn tcp_connect_cb(raw_req: *mut c_void, status: i32) {
    // SAFETY: The connect submission owns its request through this callback.
    unsafe { stream::complete(raw_req, status) };
}

unsafe extern "C-unwind" fn luv_tcp_connect(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let ctx = context(l);
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        let host = super::check_address_string(l, 2);
        let port = luajit::luaL_checkinteger(l, 3) as i32;
        let mut addr = MaybeUninit::<libc::sockaddr_storage>::zeroed();
        check_address(l, host, port, addr.as_mut_ptr());
        let cb_ref = req::continuation(l, 4);
        let raw_req = req::alloc(l, ctx, ReqKind::Connect, cb_ref);
        let ret = libuv::uv_tcp_connect(raw_req, raw, addr.as_ptr().cast(), tcp_connect_cb);
        if ret < 0 {
            let data = req::detach(raw_req);
            req::cleanup(l, data);
            luajit::lua_settop(l, -2);
            return error(l, ret);
        }
        1
    }
}

unsafe extern "C" fn tcp_close_reset_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_tcp_t` whose data was set by `handle::setup`.
    unsafe {
        let data = handle::data(raw);
        if !data.is_null() {
            handle::call_callback(data, CallbackSlot::Close, 0);
        }
    }
}

unsafe extern "C-unwind" fn luv_tcp_close_reset(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_tcp`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Tcp);
        if luajit::lua_gettop(l) >= 2 && luajit::lua_type(l, 2) > 0 {
            handle::set_callback(l, handle::data(raw), CallbackSlot::Close, 2);
        }
        result(l, libuv::uv_tcp_close_reset(raw, Some(tcp_close_reset_cb)))
    }
}

unsafe extern "C-unwind" fn luv_tcp_write_queue_size(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `stream::check` validates stream handle.
    unsafe {
        let raw = stream::check(l, 1);
        luajit::lua_pushinteger(l, libuv::uv_stream_get_write_queue_size(raw) as isize);
        1
    }
}

unsafe extern "C-unwind" fn luv_socketpair(l: *mut State) -> i32 {
    const UV_NONBLOCK_PIPE: i32 = 64;
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let socktype = match luajit::lua_type(l, 1) {
            t if t <= 0 => libc::SOCK_STREAM,
            3 => luajit::lua_tointeger(l, 1) as i32,
            4 => {
                let mut len = 0usize;
                let ptr = luajit::luaL_checklstring(l, 1, &mut len);
                let Some(kind) = parse_socket_type(core::slice::from_raw_parts(ptr, len)) else {
                    luajit::luaL_argerror(l, 1, c"invalid socket type".as_ptr().cast());
                    return 0;
                };
                kind
            }
            _ => {
                luajit::luaL_argerror(
                    l,
                    1,
                    c"socket type must be string or integer if set"
                        .as_ptr()
                        .cast(),
                );
                return 0;
            }
        };
        let protocol = match luajit::lua_type(l, 2) {
            t if t <= 0 => 0,
            3 => luajit::lua_tointeger(l, 2) as i32,
            4 => {
                let mut len = 0usize;
                let ptr = luajit::luaL_checklstring(l, 2, &mut len);
                let Some(proto) = parse_ip_protocol(core::slice::from_raw_parts(ptr, len)) else {
                    luajit::luaL_argerror(l, 2, c"invalid protocol".as_ptr().cast());
                    return 0;
                };
                proto
            }
            _ => {
                luajit::luaL_argerror(
                    l,
                    2,
                    c"protocol must be string or integer if set".as_ptr().cast(),
                );
                return 0;
            }
        };
        let mut flags = [0i32; 2];
        for (i, idx) in [(0usize, 3i32), (1usize, 4i32)] {
            if luajit::lua_type(l, idx) == 5 {
                luajit::lua_getfield(l, idx, c"nonblock".as_ptr().cast());
                if luajit::lua_toboolean(l, -1) != 0 {
                    flags[i] |= UV_NONBLOCK_PIPE;
                }
                luajit::lua_settop(l, -2);
            } else if luajit::lua_type(l, idx) > 0 {
                luajit::luaL_argerror(l, idx, c"table or nil expected".as_ptr().cast());
                return 0;
            }
        }
        let mut socks = [0i32; 2];
        let ret = crate::runtime_rs::uv::native::helpers::uv_socketpair(
            socktype,
            protocol,
            socks.as_mut_ptr(),
            flags[0],
            flags[1],
        );
        if ret < 0 {
            return error(l, ret);
        }
        luajit::lua_createtable(l, 2, 0);
        luajit::lua_pushinteger(l, socks[0] as isize);
        luajit::lua_rawseti(l, -2, 1);
        luajit::lua_pushinteger(l, socks[1] as isize);
        luajit::lua_rawseti(l, -2, 2);
        1
    }
}

/// Pure Safe Rust parser for `luv` address family names (`"unix"`, `"inet"`, `"inet6"`, etc.).
pub fn parse_address_family(name: &[u8]) -> Option<i32> {
    match name {
        b"unix" => Some(libc::AF_UNIX),
        b"inet" => Some(libc::AF_INET),
        b"inet6" => Some(libc::AF_INET6),
        b"ipx" => Some(libc::AF_IPX),
        b"appletalk" => Some(libc::AF_APPLETALK),
        #[cfg(target_os = "linux")]
        b"netlink" => Some(libc::AF_NETLINK),
        #[cfg(target_os = "linux")]
        b"x25" => Some(libc::AF_X25),
        #[cfg(target_os = "linux")]
        b"ax25" => Some(libc::AF_AX25),
        #[cfg(target_os = "linux")]
        b"atmpvc" => Some(libc::AF_ATMPVC),
        #[cfg(target_os = "linux")]
        b"packet" => Some(libc::AF_PACKET),
        _ => None,
    }
}

/// Pure Safe Rust parser for `luv` socket type names (`"stream"`, `"dgram"`, etc.).
pub fn parse_socket_type(name: &[u8]) -> Option<i32> {
    match name {
        b"stream" => Some(libc::SOCK_STREAM),
        b"dgram" => Some(libc::SOCK_DGRAM),
        b"raw" => Some(libc::SOCK_RAW),
        b"seqpacket" => Some(libc::SOCK_SEQPACKET),
        b"rdm" => Some(libc::SOCK_RDM),
        _ => None,
    }
}

/// Pure Safe Rust parser for `luv` IP protocol names (`"tcp"`, `"udp"`, `"icmp"`, `"ip"`).
pub fn parse_ip_protocol(name: &[u8]) -> Option<i32> {
    match name {
        b"tcp" => Some(libc::IPPROTO_TCP),
        b"udp" => Some(libc::IPPROTO_UDP),
        b"icmp" => Some(libc::IPPROTO_ICMP),
        b"ip" => Some(libc::IPPROTO_IP),
        _ => None,
    }
}

#[cfg(test)]
mod tcp_safe_tests {
    use super::{libc, parse_address_family, parse_ip_protocol, parse_socket_type};

    #[test]
    fn parses_valid_and_invalid_luv_socket_names() {
        assert_eq!(parse_address_family(b"unix"), Some(libc::AF_UNIX));
        assert_eq!(parse_address_family(b"inet"), Some(libc::AF_INET));
        assert_eq!(parse_address_family(b"inet6"), Some(libc::AF_INET6));
        assert_eq!(parse_address_family(b"ipx"), Some(libc::AF_IPX));
        assert_eq!(parse_address_family(b"appletalk"), Some(libc::AF_APPLETALK));
        assert_eq!(parse_address_family(b"unknown"), None);
        assert_eq!(parse_address_family(b""), None);

        assert_eq!(parse_socket_type(b"stream"), Some(libc::SOCK_STREAM));
        assert_eq!(parse_socket_type(b"dgram"), Some(libc::SOCK_DGRAM));
        assert_eq!(parse_socket_type(b"raw"), Some(libc::SOCK_RAW));
        assert_eq!(parse_socket_type(b"seqpacket"), Some(libc::SOCK_SEQPACKET));
        assert_eq!(parse_socket_type(b"rdm"), Some(libc::SOCK_RDM));
        assert_eq!(parse_socket_type(b"invalid"), None);

        assert_eq!(parse_ip_protocol(b"tcp"), Some(libc::IPPROTO_TCP));
        assert_eq!(parse_ip_protocol(b"udp"), Some(libc::IPPROTO_UDP));
        assert_eq!(parse_ip_protocol(b"icmp"), Some(libc::IPPROTO_ICMP));
        assert_eq!(parse_ip_protocol(b"ip"), Some(libc::IPPROTO_IP));
        assert_eq!(parse_ip_protocol(b"sctp"), None);
    }
}
