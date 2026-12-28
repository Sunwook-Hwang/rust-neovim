//! Pure Rust IPv4/IPv6 address conversion matching libuv `uv_ip4_addr` / `uv_ip6_addr`.

use core::ffi::CStr;
use core::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

const EINVAL: i32 = 22;

#[cfg(unix)]
use crate::cstr_arg::CStrArg;
#[cfg(unix)]
use crate::ffi::libc_ext::if_nametoindex;

fn parse_ip4_socket(text: &str, port: i32) -> Option<SocketAddrV4> {
    let parsed = text.parse::<Ipv4Addr>().ok()?;
    Some(SocketAddrV4::new(parsed, port as u16))
}

fn parse_ip6_socket(text: &str, port: i32) -> Option<SocketAddrV6> {
    let (host, scope_id) = match text.split_once('%') {
        Some((h, zone)) => {
            // Match libuv Unix `uv_ip6_addr`: resolve interface name via `if_nametoindex`,
            // leaving `sin6_scope_id = 0` on empty/unknown/numeric zone without failing EINVAL.
            #[cfg(unix)]
            let idx = std::ffi::CString::new(zone)
                .map(|c_zone| if_nametoindex(CStrArg::new(&c_zone)))
                .unwrap_or(0);
            #[cfg(not(unix))]
            let idx = {
                let _ = zone;
                0
            };
            (h, idx)
        }
        None => (text, 0),
    };
    let parsed = host.parse::<Ipv6Addr>().ok()?;
    Some(SocketAddrV6::new(parsed, port as u16, 0, scope_id))
}

/// Parses an IPv4 or IPv6 literal with libuv's `uv_ip4_addr` / `uv_ip6_addr` semantics
/// (wrapping `port` as `u16`, resolving IPv6 `%zone` via `if_nametoindex` with fallback `0`).
pub fn parse_socket_addr(ip: &CStr, port: i32) -> Result<SocketAddr, i32> {
    let Ok(text) = ip.to_str() else {
        return Err(-EINVAL);
    };
    if let Some(v4) = parse_ip4_socket(text, port) {
        return Ok(SocketAddr::V4(v4));
    }
    if let Some(v6) = parse_ip6_socket(text, port) {
        return Ok(SocketAddr::V6(v6));
    }
    Err(-EINVAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip4_and_ip6_parse() {
        let s4 = parse_ip4_socket("127.0.0.1", 8080).unwrap();
        assert_eq!(s4.port(), 8080);
        assert_eq!(*s4.ip(), Ipv4Addr::LOCALHOST);

        let s6 = parse_ip6_socket("::1", 443).unwrap();
        assert_eq!(s6.port(), 443);
        assert_eq!(*s6.ip(), Ipv6Addr::LOCALHOST);

        assert!(parse_ip4_socket("999.0.0.1", 80).is_none());

        // Match libuv C: out-of-range ports wrap via `htons((uint16_t)port)`.
        let s4_hi = parse_ip4_socket("127.0.0.1", 70000).unwrap();
        assert_eq!(s4_hi.port(), 70000u32 as u16);

        let s4_neg = parse_ip4_socket("127.0.0.1", -1).unwrap();
        assert_eq!(s4_neg.port(), u16::MAX);

        let s6_num_zone = parse_ip6_socket("fe80::1%1", 80).unwrap();
        assert_eq!(s6_num_zone.scope_id(), 0);

        let s6_empty_zone = parse_ip6_socket("fe80::1%", 80).unwrap();
        assert_eq!(s6_empty_zone.scope_id(), 0);

        assert_eq!(
            parse_socket_addr(c"127.0.0.1", 8080),
            Ok(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 8080)))
        );
        assert_eq!(parse_socket_addr(c"not-an-ip", 80), Err(-EINVAL));
    }
}
