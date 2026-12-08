//! Rust `luv` TCP handle (`uv_tcp`), inheriting `uv_stream` and `uv_handle`.

use super::posix as libc;
use core::ffi::{CStr, c_void};
use core::mem::size_of;
use std::io::Write;

use crate::ffi::libuv;

use super::{CallbackSlot, HandleKind, LuvStack, ReqKind, SafeMethod, handle, req, stream};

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

/// Parse a NUL-terminated IPv4 or IPv6 address + port into `libc::sockaddr_storage`.
pub(super) fn parse_address_storage(
    host: *const core::ffi::c_char,
    port: i32,
) -> Option<libc::sockaddr_storage> {
    let mut out = libc::sockaddr_storage::default();
    // SAFETY: `host` is a NUL-terminated C string and `out` is a writable `sockaddr_storage`.
    let ok = unsafe {
        if libuv::uv_ip4_addr(host, port, (&raw mut out).cast()) == 0 {
            out.ss_family = libc::AF_INET as _;
            true
        } else if libuv::uv_ip6_addr(host, port, (&raw mut out).cast()) == 0 {
            out.ss_family = libc::AF_INET6 as _;
            true
        } else {
            false
        }
    };
    ok.then_some(out)
}

#[inline(never)]
pub(super) fn check_address(s: LuvStack, host_idx: i32, port: i32) -> libc::sockaddr_storage {
    let host = s.check_cstr_ptr(host_idx);
    match parse_address_storage(host.cast(), port) {
        Some(addr) => addr,
        None => {
            let host_str = String::from_utf8_lossy(s.bytes_at(host_idx));
            s.raise_error(&format!("Invalid IP address or port [{host_str}:{port}]"));
        }
    }
}

/// Format an `AF_INET` or `AF_INET6` `sockaddr_storage` into `(family_name, ip_len, port)`,
/// writing the IP string into `ip_buf` using pure Safe Rust `std::net` formatters.
pub(super) fn format_sockaddr_storage(
    storage: &libc::sockaddr_storage,
    ip_buf: &mut [u8; 64],
) -> Result<(&'static CStr, usize, u16), i32> {
    let Some(sock) = storage.to_socket_addr() else {
        return Err(-libc::EAFNOSUPPORT);
    };
    let total = ip_buf.len();
    let mut cursor = ip_buf.as_mut_slice();
    let (fam_name, port) = match sock {
        std::net::SocketAddr::V4(v4) => {
            let _ = write!(cursor, "{}", v4.ip());
            (c"inet", v4.port())
        }
        std::net::SocketAddr::V6(v6) => {
            let _ = write!(cursor, "{}", v6.ip());
            (c"inet6", v6.port())
        }
    };
    let ip_len = total - cursor.len();
    Ok((fam_name, ip_len, port))
}

/// Push a Lua `{ ip = ..., family = "inet"|"inet6", port = ... }` table from `sockaddr_storage`.
#[inline(never)]
pub(super) fn push_sockaddr(s: LuvStack, storage: &libc::sockaddr_storage) -> i32 {
    let mut ip_buf = [0u8; 64];
    let (fam_name, ip_len, port) = match format_sockaddr_storage(storage, &mut ip_buf) {
        Ok(parsed) => parsed,
        Err(status) => return s.push_error(status),
    };
    s.create_table(0, 3);
    s.set_str_field(c"ip", &ip_buf[..ip_len]);
    s.set_str_field(c"family", fam_name.to_bytes());
    s.set_int_field(c"port", port as isize);
    1
}

/// Query a socket address (`getsockname` / `getpeername`) on a validated TCP or UDP handle.
pub(super) fn query_sockname(s: LuvStack, kind: HandleKind, peer: bool) -> i32 {
    let mut storage = libc::sockaddr_storage::default();
    let mut len = size_of::<libc::sockaddr_storage>() as i32;
    let raw = handle::check_kind(s, 1, kind);
    // SAFETY: `check_kind` validated `raw` and `storage` is writable for `len` bytes.
    let ret = unsafe {
        let out = (&raw mut storage).cast();
        match (kind, peer) {
            (HandleKind::Tcp, false) => libuv::uv_tcp_getsockname(raw, out, &mut len),
            (HandleKind::Tcp, true) => libuv::uv_tcp_getpeername(raw, out, &mut len),
            (HandleKind::Udp, false) => libuv::uv_udp_getsockname(raw, out, &mut len),
            (HandleKind::Udp, true) => libuv::uv_udp_getpeername(raw, out, &mut len),
            _ => -libc::EINVAL,
        }
    };
    if ret < 0 {
        return s.push_error(ret);
    }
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
    match parse_af_flags(s, 1) {
        Some(f) => handle::init_handle_arg(s, HandleKind::Tcp, f, libuv::uv_tcp_init_ex),
        None => handle::init_simple_handle(s, HandleKind::Tcp, libuv::uv_tcp_init),
    }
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
    handle::run_handle_op_arg2(s, HandleKind::Tcp, enable, delay, libuv::uv_tcp_keepalive)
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

/// Shared socket bind implementation for `uv_tcp_bind` and `uv_udp_bind`.
pub(super) fn bind_sockaddr(
    s: LuvStack,
    kind: HandleKind,
    flags: u32,
    op: unsafe extern "C" fn(*mut c_void, *const c_void, u32) -> i32,
) -> i32 {
    let port = s.check_integer(3) as i32;
    let _ = handle::check_kind(s, 1, kind);
    let addr = check_address(s, 2, port);
    handle::run_handle_op_arg2(s, kind, (&raw const addr).cast(), flags, op)
}

fn luv_tcp_bind(s: LuvStack) -> i32 {
    let flags = parse_tcp_bind_flags(s, 4);
    bind_sockaddr(s, HandleKind::Tcp, flags, libuv::uv_tcp_bind)
}

fn luv_tcp_getsockname(s: LuvStack) -> i32 {
    query_sockname(s, HandleKind::Tcp, false)
}

fn luv_tcp_getpeername(s: LuvStack) -> i32 {
    query_sockname(s, HandleKind::Tcp, true)
}

fn luv_tcp_connect(s: LuvStack) -> i32 {
    let port = s.check_integer(3) as i32;
    let raw = handle::check_kind(s, 1, HandleKind::Tcp);
    let addr = check_address(s, 2, port);
    // SAFETY: `check_kind` validated `raw`; `req::alloc` roots the request.
    unsafe {
        let cb_ref = req::continuation(s, 4);
        let raw_req = req::alloc(s, ReqKind::Connect, cb_ref);
        let ret =
            libuv::uv_tcp_connect(raw_req, raw, (&raw const addr).cast(), stream::complete_cb);
        req::finish_submit(s, raw_req, ret)
    }
}

unsafe extern "C" fn tcp_close_reset_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_tcp_t` whose data was set by `handle::setup`.
    // Delegate to `handle::close_cb` so close callback dispatch, `unref_handle`, and early-GC
    // `free_handle` share the single unified handle-close lifecycle invariant.
    unsafe { handle::close_cb(raw) };
}

fn luv_tcp_close_reset(s: LuvStack) -> i32 {
    let raw = handle::check_kind(s, 1, HandleKind::Tcp);
    let has_cb = s.get_top() >= 2 && s.type_at(2) > 0;
    if has_cb {
        s.check_callable(2);
    }
    // SAFETY: `handle::check_kind` validated `raw`; only install `CallbackSlot::Close`
    // if the handle is not already closing and `uv_tcp_close_reset` accepted the close.
    let status = unsafe {
        if crate::runtime_rs::uv::luv_handle::handle_is_closing(raw) != 0 {
            return s.push_error(-libc::EBADF);
        }
        let status = libuv::uv_tcp_close_reset(raw, Some(tcp_close_reset_cb));
        if status >= 0 && has_cb {
            handle::set_callback(s, &mut *handle::data(raw), CallbackSlot::Close, 2);
        }
        status
    };
    s.push_result(status)
}

fn luv_tcp_write_queue_size(s: LuvStack) -> i32 {
    stream::queue_size(s)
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
    use super::{
        format_sockaddr_storage, libc, parse_address_family, parse_address_storage,
        parse_ip_protocol, parse_socket_type,
    };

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

    #[test]
    fn sockaddr_storage_round_trips_ipv4_and_ipv6_in_safe_rust() {
        let mut buf = [0u8; 64];

        let v4 = parse_address_storage(c"127.0.0.1".as_ptr(), 8080).expect("valid ipv4");
        let (fam, len, port) = format_sockaddr_storage(&v4, &mut buf).expect("format ipv4");
        assert_eq!(fam, c"inet");
        assert_eq!(&buf[..len], b"127.0.0.1");
        assert_eq!(port, 8080);

        let v6 = parse_address_storage(c"::1".as_ptr(), 443).expect("valid ipv6");
        let (fam, len, port) = format_sockaddr_storage(&v6, &mut buf).expect("format ipv6");
        assert_eq!(fam, c"inet6");
        assert_eq!(&buf[..len], b"::1");
        assert_eq!(port, 443);

        assert!(parse_address_storage(c"not-an-ip".as_ptr(), 80).is_none());

        let unspec = libc::sockaddr_storage::default();
        assert_eq!(
            format_sockaddr_storage(&unspec, &mut buf),
            Err(-libc::EAFNOSUPPORT)
        );

        let direct_v4 =
            libc::sockaddr_storage::from_ipv4(std::net::Ipv4Addr::new(10, 0, 0, 1), 9000);
        let (fam, len, port) = format_sockaddr_storage(&direct_v4, &mut buf).expect("direct v4");
        assert_eq!(fam, c"inet");
        assert_eq!(&buf[..len], b"10.0.0.1");
        assert_eq!(port, 9000);

        let direct_v6 = libc::sockaddr_storage::from_ipv6(std::net::Ipv6Addr::LOCALHOST, 8443, 3);
        let (fam, len, port) = format_sockaddr_storage(&direct_v6, &mut buf).expect("direct v6");
        assert_eq!(fam, c"inet6");
        assert_eq!(&buf[..len], b"::1");
        assert_eq!(port, 8443);
        if let Some(std::net::SocketAddr::V6(v6)) = direct_v6.to_socket_addr() {
            assert_eq!(v6.scope_id(), 3);
        } else {
            panic!("expected V6 SocketAddr");
        }
    }
}
