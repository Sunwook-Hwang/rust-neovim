//! Rust `luv` TCP handle (`uv_tcp`), inheriting `uv_stream` and `uv_handle`.

use super::posix as libc;
use core::ffi::{CStr, c_void};
use core::mem::{MaybeUninit, size_of};

use crate::ffi::libuv;

use super::{
    CallbackSlot, HandleKind, LuvStack, ReqKind, SafeMethod, context, handle, req, stream,
};

pub(super) const FUNCTIONS: &[SafeMethod] = &[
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

pub(super) const METHODS: &[SafeMethod] = &[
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
pub(super) fn check_address(s: LuvStack, host_idx: i32, port: i32) -> libc::sockaddr_storage {
    let host = s.check_cstr_ptr(host_idx);
    let mut out = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    // SAFETY: `host` is a NUL-terminated Lua string and `out` is writable `sockaddr_storage`.
    let rc = unsafe { parse_sockaddr(host.cast(), port, out.as_mut_ptr()) };
    if rc < 0 {
        let host_str = String::from_utf8_lossy(s.bytes_at(host_idx));
        s.raise_error(&format!("Invalid IP address or port [{host_str}:{port}]"));
    }
    // SAFETY: `parse_sockaddr` returned 0, initializing `out`.
    unsafe { out.assume_init() }
}

/// Push a Lua `{ ip = ..., family = "inet"|"inet6", port = ... }` table from `sockaddr_storage`.
#[inline(never)]
pub(super) fn push_sockaddr(s: LuvStack, storage: &libc::sockaddr_storage) -> i32 {
    let mut ip_buf = [0u8; 64];
    let family = i32::from(storage.ss_family);
    // SAFETY: `storage` was populated by `uv_*_getsockname`/`getpeername` or `uv_udp_recv_cb`.
    let (fam_name, port, status): (&CStr, u16, i32) = unsafe {
        if family == libc::AF_INET {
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
            return s.push_error(-libc::EAFNOSUPPORT);
        }
    };
    if status < 0 {
        return s.push_error(status);
    }
    let ip_len = ip_buf.iter().position(|&b| b == 0).unwrap_or(ip_buf.len());
    s.create_table(0, 3);
    s.set_str_field(c"ip", &ip_buf[..ip_len]);
    s.set_str_field(c"family", fam_name.to_bytes());
    s.set_int_field(c"port", port as isize);
    1
}

/// Query a socket address (`getsockname` / `getpeername`) on a validated TCP or UDP handle.
pub(super) fn query_sockname(
    s: LuvStack,
    kind: HandleKind,
    op: unsafe extern "C" fn(*const c_void, *mut c_void, *mut i32) -> i32,
) -> i32 {
    let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    let mut len = size_of::<libc::sockaddr_storage>() as i32;
    let raw = handle::check_kind(s, 1, kind);
    // SAFETY: `check_kind` validated `raw` and `storage` is writable for `len` bytes.
    let ret = unsafe { op(raw, storage.as_mut_ptr().cast(), &mut len) };
    if ret < 0 {
        return s.push_error(ret);
    }
    // SAFETY: `op` returned 0, initializing `storage`.
    let storage = unsafe { storage.assume_init() };
    push_sockaddr(s, &storage)
}

fn parse_af_flags(s: LuvStack, idx: i32) -> Option<u32> {
    let kind = s.type_at(idx);
    if kind <= super::NIL {
        return None;
    }
    if s.is_number(idx) {
        return Some(s.to_integer(idx) as u32);
    }
    if kind != super::STRING {
        s.arg_error(idx, c"expected string or integer");
    }
    let bytes = s.bytes_at(idx);
    let Some(family) = parse_address_family(bytes) else {
        let name = String::from_utf8_lossy(bytes);
        s.raise_error(&format!("invalid or unknown address family: '{name}'"));
    };
    Some(family as u32)
}

fn luv_new_tcp(s: LuvStack) -> i32 {
    let flags = parse_af_flags(s, 1);
    // SAFETY: `s.raw()` is a live Lua state; `handle::alloc` and `uv_tcp_init*` initialize the handle.
    unsafe {
        let ctx = context(s.raw());
        let raw = handle::alloc(s.raw(), HandleKind::Tcp);
        let ret = match flags {
            Some(f) => libuv::uv_tcp_init_ex((*ctx).loop_, raw, f),
            None => libuv::uv_tcp_init((*ctx).loop_, raw),
        };
        if ret < 0 {
            handle::discard_uninitialized(s.raw(), raw);
            return s.push_error(ret);
        }
        handle::setup(s.raw(), ctx, raw, HandleKind::Tcp);
    }
    1
}

fn luv_tcp_open(s: LuvStack) -> i32 {
    let sock = s.check_integer(2) as i32;
    handle::run_handle_op_i32(s, HandleKind::Tcp, sock, libuv::uv_tcp_open)
}

fn luv_tcp_nodelay(s: LuvStack) -> i32 {
    s.check_type(2, 1); // LUA_TBOOLEAN
    let enable = i32::from(s.to_bool(2));
    handle::run_handle_op_i32(s, HandleKind::Tcp, enable, libuv::uv_tcp_nodelay)
}

fn luv_tcp_keepalive(s: LuvStack) -> i32 {
    s.check_type(2, 1); // LUA_TBOOLEAN
    let enable = i32::from(s.to_bool(2));
    let delay = if enable != 0 {
        s.check_integer(3) as u32
    } else {
        0
    };
    // SAFETY: `handle::check_kind` validates `uv_tcp`.
    let status = unsafe {
        libuv::uv_tcp_keepalive(handle::check_kind(s, 1, HandleKind::Tcp), enable, delay)
    };
    s.push_result(status)
}

fn luv_tcp_simultaneous_accepts(s: LuvStack) -> i32 {
    s.check_type(2, 1);
    let enable = i32::from(s.to_bool(2));
    handle::run_handle_op_i32(
        s,
        HandleKind::Tcp,
        enable,
        libuv::uv_tcp_simultaneous_accepts,
    )
}

fn parse_tcp_bind_flags(s: LuvStack, idx: i32) -> u32 {
    let mut flags = 0u32;
    if s.get_top() >= idx && s.type_at(idx) == 5 {
        s.get_field(idx, c"ipv6only");
        if s.to_bool(-1) {
            flags |= 1; // UV_TCP_IPV6ONLY
        }
        s.set_top(-2);
    }
    flags
}

fn luv_tcp_bind(s: LuvStack) -> i32 {
    let port = s.check_integer(3) as i32;
    let flags = parse_tcp_bind_flags(s, 4);
    let raw = handle::check_kind(s, 1, HandleKind::Tcp);
    let addr = check_address(s, 2, port);
    // SAFETY: `check_kind` validated `raw` and `check_address` initialized `addr`.
    let status = unsafe { libuv::uv_tcp_bind(raw, (&raw const addr).cast(), flags) };
    s.push_result(status)
}

fn luv_tcp_getsockname(s: LuvStack) -> i32 {
    let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed();
    let mut len = size_of::<libc::sockaddr_storage>() as i32;
    let raw = handle::check_kind(s, 1, HandleKind::Tcp);
    // SAFETY: `check_kind` validated `raw` and `storage` is writable for `len` bytes.
    let ret = unsafe { libuv::uv_tcp_getsockname(raw, storage.as_mut_ptr().cast(), &mut len) };
    if ret < 0 {
        return s.push_error(ret);
    }
    // SAFETY: `uv_tcp_getsockname` returned 0, initializing `storage`.
    let storage = unsafe { storage.assume_init() };
    push_sockaddr(s, &storage)
}

fn luv_tcp_getpeername(s: LuvStack) -> i32 {
    query_sockname(s, HandleKind::Tcp, libuv::uv_tcp_getpeername)
}

fn luv_tcp_connect(s: LuvStack) -> i32 {
    let port = s.check_integer(3) as i32;
    let raw = handle::check_kind(s, 1, HandleKind::Tcp);
    let addr = check_address(s, 2, port);
    // SAFETY: `check_kind` validated `raw`; `req::alloc` roots the request.
    unsafe {
        let ctx = context(s.raw());
        let cb_ref = req::continuation(s, 4);
        let raw_req = req::alloc(s.raw(), ctx, ReqKind::Connect, cb_ref);
        let ret =
            libuv::uv_tcp_connect(raw_req, raw, (&raw const addr).cast(), stream::complete_cb);
        if ret < 0 {
            let data = req::detach(raw_req);
            req::cleanup(s.raw(), data);
            s.set_top(-2);
            return s.push_error(ret);
        }
    }
    1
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

fn luv_tcp_close_reset(s: LuvStack) -> i32 {
    let has_cb = s.get_top() >= 2 && s.type_at(2) > 0;
    // SAFETY: `handle::check_kind` validates `uv_tcp`.
    let status = unsafe {
        let raw = handle::check_kind(s, 1, HandleKind::Tcp);
        if has_cb {
            handle::set_callback(s.raw(), handle::data(raw), CallbackSlot::Close, 2);
        }
        libuv::uv_tcp_close_reset(raw, Some(tcp_close_reset_cb))
    };
    s.push_result(status)
}

fn luv_tcp_write_queue_size(s: LuvStack) -> i32 {
    // SAFETY: `stream::check` validates the live stream handle.
    let size = unsafe { libuv::uv_stream_get_write_queue_size(stream::check(s, 1)) };
    s.push_integer(size as isize);
    1
}

fn parse_socketpair_args(s: LuvStack) -> (i32, i32, [i32; 2]) {
    const UV_NONBLOCK_PIPE: i32 = 64;
    let socktype = match s.type_at(1) {
        t if t <= 0 => libc::SOCK_STREAM,
        3 => s.to_integer(1) as i32,
        4 => match parse_socket_type(s.check_lstring(1)) {
            Some(kind) => kind,
            None => s.arg_error(1, c"invalid socket type"),
        },
        _ => s.arg_error(1, c"socket type must be string or integer if set"),
    };
    let protocol = match s.type_at(2) {
        t if t <= 0 => 0,
        3 => s.to_integer(2) as i32,
        4 => match parse_ip_protocol(s.check_lstring(2)) {
            Some(proto) => proto,
            None => s.arg_error(2, c"invalid protocol"),
        },
        _ => s.arg_error(2, c"protocol must be string or integer if set"),
    };
    let mut flags = [0i32; 2];
    for (i, idx) in [(0usize, 3i32), (1usize, 4i32)] {
        if s.type_at(idx) == 5 {
            s.get_field(idx, c"nonblock");
            if s.to_bool(-1) {
                flags[i] |= UV_NONBLOCK_PIPE;
            }
            s.set_top(-2);
        } else if s.type_at(idx) > 0 {
            s.arg_error(idx, c"table or nil expected");
        }
    }
    (socktype, protocol, flags)
}

fn luv_socketpair(s: LuvStack) -> i32 {
    let (socktype, protocol, flags) = parse_socketpair_args(s);
    let mut socks = [0i32; 2];
    // SAFETY: `socks` is a writable 2-element `i32` array.
    let ret = unsafe {
        crate::runtime_rs::uv::native::helpers::uv_socketpair(
            socktype,
            protocol,
            socks.as_mut_ptr(),
            flags[0],
            flags[1],
        )
    };
    if ret < 0 {
        return s.push_error(ret);
    }
    s.create_table(2, 0);
    s.push_integer(socks[0] as isize);
    s.raw_seti(-2, 1);
    s.push_integer(socks[1] as isize);
    s.raw_seti(-2, 2);
    1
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
