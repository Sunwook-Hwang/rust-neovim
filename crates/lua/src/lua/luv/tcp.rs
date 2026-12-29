//! Rust `luv` TCP handle (`uv_tcp`), inheriting `uv_stream` and `uv_handle`.

use super::posix as libc;
use core::ffi::CStr;
use std::io::Write;

use super::native::{self as uv, Native};
use super::{CallbackSlot, LuvStack, ReqKind, SafeMethod, handle, req, stream};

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

/// Parse a NUL-terminated IPv4 or IPv6 address + port into `libc::sockaddr_storage`
/// using Safe Rust `runtime_rs::uv::stream::parse_tcp_address` and `sockaddr_storage`.
pub(super) fn parse_address_storage(host: &CStr, port: i32) -> Option<libc::sockaddr_storage> {
    match crate::runtime_rs::uv::stream::parse_tcp_address(host, port).ok()? {
        std::net::SocketAddr::V4(v4) => {
            Some(libc::sockaddr_storage::from_ipv4(*v4.ip(), v4.port()))
        }
        std::net::SocketAddr::V6(v6) => Some(libc::sockaddr_storage::from_ipv6(
            *v6.ip(),
            v6.port(),
            v6.scope_id(),
        )),
    }
}

#[inline(never)]
pub(super) fn check_address(s: LuvStack, host_idx: i32, port: i32) -> libc::sockaddr_storage {
    let host_bytes = s.check_c_bytes(host_idx);
    if let Ok(c_host) = std::ffi::CString::new(host_bytes)
        && let Some(addr) = parse_address_storage(&c_host, port)
    {
        return addr;
    }
    let port = format!(":{port}]");
    s.raise_error([b"Invalid IP address or port [", host_bytes, port.as_bytes()].concat());
}

/// The host in argument 2 and the port in argument 3, checked in this order.
fn check_host_and_port(s: LuvStack) -> libc::sockaddr_storage {
    let _ = s.check_lstring(2);
    let port = s.check_integer(3) as i32;
    check_address(s, 2, port)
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
pub(super) fn query_sockname<K: handle::Checked>(s: LuvStack, op: uv::AddressOf<K>) -> i32 {
    let handle = handle::check::<K>(s, 1);
    match uv::address_of(handle.target(), op) {
        Ok(address) => push_sockaddr(s, &address),
        Err(status) => s.push_error(status),
    }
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
    let bytes = s.c_bytes_at(idx);
    let Some(family) = parse_address_family(bytes) else {
        s.arg_error_bytes(idx, &[b"invalid or unknown address family: '", bytes, b"'"]);
    };
    Some(family as u32)
}

fn luv_new_tcp(s: LuvStack) -> i32 {
    match parse_af_flags(s, 1) {
        Some(f) => handle::new_with(s, |loop_, tcp| uv::uv_tcp_init_ex(loop_, tcp, f)),
        None => handle::new(s, uv::uv_tcp_init),
    }
}

fn luv_tcp_open(s: LuvStack) -> i32 {
    let sock = |s: LuvStack| s.check_integer(2) as i32;
    handle::run_open_with(s, sock, |tcp, sock| uv::uv_tcp_open(tcp, sock))
}

fn luv_tcp_nodelay(s: LuvStack) -> i32 {
    let enable = |s: LuvStack| i32::from(s.check_bool(2));
    handle::run_arg(s, enable, uv::uv_tcp_nodelay)
}

fn luv_tcp_keepalive(s: LuvStack) -> i32 {
    let args = |s: LuvStack| {
        let enable = s.check_bool(2);
        let delay = if enable { s.check_integer(3) as u32 } else { 0 };
        (i32::from(enable), delay)
    };
    handle::run_arg2(s, args, uv::uv_tcp_keepalive)
}

fn luv_tcp_simultaneous_accepts(s: LuvStack) -> i32 {
    let enable = |s: LuvStack| i32::from(s.check_bool(2));
    handle::run_arg(s, enable, uv::uv_tcp_simultaneous_accepts)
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
pub(super) fn bind_sockaddr<K: handle::Checked>(
    s: LuvStack,
    flags: fn(LuvStack, i32) -> u32,
    op: impl FnOnce(Native<'_, K>, &libc::sockaddr_storage, u32) -> i32,
) -> i32 {
    let handle = handle::check::<K>(s, 1);
    let address = check_host_and_port(s);
    s.push_result(op(handle.native(), &address, flags(s, 4)))
}

fn luv_tcp_bind(s: LuvStack) -> i32 {
    bind_sockaddr(s, parse_tcp_bind_flags, |tcp, address, flags| {
        uv::uv_tcp_bind(tcp, address, flags)
    })
}

fn luv_tcp_getsockname(s: LuvStack) -> i32 {
    query_sockname(s, uv::uv_tcp_getsockname)
}

fn luv_tcp_getpeername(s: LuvStack) -> i32 {
    query_sockname(s, uv::uv_tcp_getpeername)
}

fn luv_tcp_connect(s: LuvStack) -> i32 {
    let tcp = handle::check(s, 1);
    let address = check_host_and_port(s);
    let cb_ref = req::continuation(s, 4);
    let r = req::alloc(s, ReqKind::Connect, cb_ref);
    let closing = tcp.native().open().is_none();
    let status = if closing && stream::is_connecting(handle::check(s, 1).native()) {
        -libc::EALREADY
    } else {
        r.request.submit(|r| {
            tcp.submit(r, |r, tcp| {
                uv::uv_tcp_connect(r, tcp, &address, stream::complete)
            })
        })
    };
    req::finish_submit(s, &r, status)
}

fn luv_tcp_close_reset(s: LuvStack) -> i32 {
    let tcp = handle::check::<uv::Tcp>(s, 1);
    let has_cb = s.get_top() >= 2 && s.type_at(2) > 0;
    if has_cb {
        s.check_callable(2);
    }
    let Some(open) = tcp.native().open() else {
        return s.push_error(-libc::EBADF);
    };
    let status = uv::uv_tcp_close_reset(open, handle::close_cb);
    if status >= 0 && has_cb {
        handle::set_callback(s, &tcp, CallbackSlot::Close, 2);
    }
    s.push_result(status)
}

fn luv_tcp_write_queue_size(s: LuvStack) -> i32 {
    handle::check::<uv::Tcp>(s, 1);
    stream::queue_size(s)
}

fn parse_socketpair_args(s: LuvStack) -> (i32, i32, [i32; 2]) {
    const UV_NONBLOCK_PIPE: i32 = 64;
    let socktype = match s.type_at(1) {
        t if t <= 0 => libc::SOCK_STREAM,
        _ if s.is_number(1) => s.to_integer(1) as i32,
        super::STRING => match parse_socket_type(s.c_bytes_at(1)) {
            Some(kind) => kind,
            None => s.arg_error_bytes(1, &[b"invalid socket type: ", s.c_bytes_at(1)]),
        },
        _ => s.arg_type_error(1, "socket type must be string or integer if set"),
    };
    let protocol = match s.type_at(2) {
        t if t <= 0 => 0,
        _ if s.is_number(2) => s.to_integer(2) as i32,
        super::STRING => match parse_ip_protocol(s.c_bytes_at(2)) {
            Some(proto) => proto,
            None => s.arg_error_bytes(2, &[b"invalid protocol: ", s.c_bytes_at(2)]),
        },
        _ => s.arg_type_error(2, "protocol must be string or integer if set"),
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
            s.arg_type_error(idx, "table or nil expected");
        }
    }
    (socktype, protocol, flags)
}

fn luv_socketpair(s: LuvStack) -> i32 {
    let (socktype, protocol, flags) = parse_socketpair_args(s);
    let socks = match crate::runtime_rs::uv::native::helpers::socketpair_owned(
        socktype, protocol, flags[0], flags[1],
    ) {
        Ok(socks) => socks,
        Err(status) => return s.push_error(status),
    };
    s.create_table(2, 0);
    for (n, sock) in (1..).zip(socks) {
        s.push_integer(std::os::fd::IntoRawFd::into_raw_fd(sock) as isize);
        s.raw_seti(-2, n);
    }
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

/// What `find` takes from the first entry of /etc/protocols, the file of getprotobyname(3) and
/// getprotobynumber(3), that it takes something from. It gets the number and then the names.
fn from_protocols<T>(find: impl Fn(i32, std::str::SplitWhitespace<'_>) -> Option<T>) -> Option<T> {
    let file = std::fs::read_to_string("/etc/protocols").ok()?;
    file.lines().find_map(|line| {
        let entry = line.split('#').next()?;
        find(
            entry.split_whitespace().nth(1)?.parse().ok()?,
            entry.split_whitespace(),
        )
    })
}

/// The name of an IP protocol.
pub fn ip_protocol_name(protocol: i32) -> Option<std::borrow::Cow<'static, str>> {
    match protocol {
        libc::IPPROTO_IP => Some("ip".into()),
        libc::IPPROTO_ICMP => Some("icmp".into()),
        libc::IPPROTO_TCP => Some("tcp".into()),
        libc::IPPROTO_UDP => Some("udp".into()),
        _ => from_protocols(|number, mut names| {
            (number == protocol).then(|| names.next().map(|name| name.to_owned().into()))?
        }),
    }
}

/// The number of the IP protocol with this name or alias.
pub fn parse_ip_protocol(name: &[u8]) -> Option<i32> {
    match name {
        b"tcp" => Some(libc::IPPROTO_TCP),
        b"udp" => Some(libc::IPPROTO_UDP),
        b"icmp" => Some(libc::IPPROTO_ICMP),
        b"ip" => Some(libc::IPPROTO_IP),
        _ => from_protocols(|number, names| {
            // The second word is the number.
            let mut names = names.enumerate().filter(|&(at, _)| at != 1);
            names
                .any(|(_, known)| known.as_bytes() == name)
                .then_some(number)
        }),
    }
}

#[cfg(test)]
mod tcp_safe_tests {
    use super::{
        format_sockaddr_storage, ip_protocol_name, libc, parse_address_family,
        parse_address_storage, parse_ip_protocol, parse_socket_type,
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
        assert_eq!(parse_ip_protocol(b"no such protocol"), None);
        assert_eq!(ip_protocol_name(libc::IPPROTO_UDP).as_deref(), Some("udp"));
        assert_eq!(ip_protocol_name(-999), None);
    }

    #[test]
    fn sockaddr_storage_round_trips_ipv4_and_ipv6_in_safe_rust() {
        let mut buf = [0u8; 64];

        let v4 = parse_address_storage(c"127.0.0.1", 8080).expect("valid ipv4");
        let (fam, len, port) = format_sockaddr_storage(&v4, &mut buf).expect("format ipv4");
        assert_eq!(fam, c"inet");
        assert_eq!(&buf[..len], b"127.0.0.1");
        assert_eq!(port, 8080);

        let v6 = parse_address_storage(c"::1", 443).expect("valid ipv6");
        let (fam, len, port) = format_sockaddr_storage(&v6, &mut buf).expect("format ipv6");
        assert_eq!(fam, c"inet6");
        assert_eq!(&buf[..len], b"::1");
        assert_eq!(port, 443);

        assert!(parse_address_storage(c"not-an-ip", 80).is_none());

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
