//! Pure Rust IPv4/IPv6 address conversion (`uv_ip4_addr`, `uv_ip6_addr`).

use core::ffi::{CStr, c_char, c_void};
use core::net::{Ipv4Addr, Ipv6Addr};

const EINVAL: i32 = 22;
const AF_INET: u8 = 2;
#[cfg(target_os = "macos")]
const AF_INET6: u8 = 30;
#[cfg(target_os = "linux")]
const AF_INET6: u16 = 10;

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Default)]
struct SockaddrIn {
    sin_len: u8,
    sin_family: u8,
    sin_port: u16,
    sin_addr: u32,
    sin_zero: [u8; 8],
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Default)]
struct SockaddrIn {
    sin_family: u16,
    sin_port: u16,
    sin_addr: u32,
    sin_zero: [u8; 8],
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Default)]
struct SockaddrIn6 {
    sin6_len: u8,
    sin6_family: u8,
    sin6_port: u16,
    sin6_flowinfo: u32,
    sin6_addr: [u8; 16],
    sin6_scope_id: u32,
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Default)]
struct SockaddrIn6 {
    sin6_family: u16,
    sin6_port: u16,
    sin6_flowinfo: u32,
    sin6_addr: [u8; 16],
    sin6_scope_id: u32,
}

use crate::ffi::libc_ext::if_nametoindex;

fn parse_ip4_addr(text: &str, port: i32) -> Option<SockaddrIn> {
    let parsed = text.parse::<Ipv4Addr>().ok()?;
    Some(SockaddrIn {
        #[cfg(target_os = "macos")]
        sin_len: core::mem::size_of::<SockaddrIn>() as u8,
        #[cfg(target_os = "macos")]
        sin_family: AF_INET,
        #[cfg(target_os = "linux")]
        sin_family: u16::from(AF_INET),
        sin_port: (port as u16).to_be(),
        sin_addr: u32::from_ne_bytes(parsed.octets()),
        sin_zero: [0; 8],
    })
}

fn parse_ip6_addr(text: &str, port: i32) -> Option<SockaddrIn6> {
    let (host, scope_id) = match text.split_once('%') {
        Some((h, zone)) => {
            // Match libuv Unix `uv_ip6_addr`: resolve interface name via `if_nametoindex`,
            // leaving `sin6_scope_id = 0` on empty/unknown/numeric zone without failing EINVAL.
            let idx = std::ffi::CString::new(zone)
                .map(|c_zone| {
                    // SAFETY: `c_zone` is NUL-terminated.
                    unsafe { if_nametoindex(c_zone.as_ptr()) }
                })
                .unwrap_or(0);
            (h, idx)
        }
        None => (text, 0),
    };
    let parsed = host.parse::<Ipv6Addr>().ok()?;
    Some(SockaddrIn6 {
        #[cfg(target_os = "macos")]
        sin6_len: core::mem::size_of::<SockaddrIn6>() as u8,
        #[cfg(target_os = "macos")]
        sin6_family: AF_INET6,
        #[cfg(target_os = "linux")]
        sin6_family: AF_INET6,
        sin6_port: (port as u16).to_be(),
        sin6_flowinfo: 0,
        sin6_addr: parsed.octets(),
        sin6_scope_id: scope_id,
    })
}

/// # Safety
/// `ip` must be a valid NUL-terminated string; `addr` must point to properly aligned, writable `sockaddr_in`.
pub unsafe fn uv_ip4_addr(ip: *const c_char, port: i32, addr: *mut c_void) -> i32 {
    if ip.is_null() || addr.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `ip` is a NUL-terminated C string and `addr` is writable for `SockaddrIn`.
    unsafe {
        let Ok(text) = CStr::from_ptr(ip).to_str() else {
            return -EINVAL;
        };
        let Some(value) = parse_ip4_addr(text, port) else {
            return -EINVAL;
        };
        addr.cast::<SockaddrIn>().write(value);
    }
    0
}

/// # Safety
/// `ip` must be a valid NUL-terminated string; `addr` must point to properly aligned, writable `sockaddr_in6`.
pub unsafe fn uv_ip6_addr(ip: *const c_char, port: i32, addr: *mut c_void) -> i32 {
    if ip.is_null() || addr.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `ip` is a NUL-terminated C string and `addr` is writable for `SockaddrIn6`.
    unsafe {
        let Ok(text) = CStr::from_ptr(ip).to_str() else {
            return -EINVAL;
        };
        let Some(value) = parse_ip6_addr(text, port) else {
            return -EINVAL;
        };
        addr.cast::<SockaddrIn6>().write(value);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip4_and_ip6_parse() {
        let s4 = parse_ip4_addr("127.0.0.1", 8080).unwrap();
        assert_eq!(u16::from_be(s4.sin_port), 8080);
        assert_eq!(
            Ipv4Addr::from(s4.sin_addr.to_ne_bytes()),
            Ipv4Addr::LOCALHOST
        );

        let s6 = parse_ip6_addr("::1", 443).unwrap();
        assert_eq!(u16::from_be(s6.sin6_port), 443);
        assert_eq!(Ipv6Addr::from(s6.sin6_addr), Ipv6Addr::LOCALHOST);

        assert!(parse_ip4_addr("999.0.0.1", 80).is_none());

        // Match libuv C: out-of-range ports wrap via `htons((uint16_t)port)`.
        let s4_hi = parse_ip4_addr("127.0.0.1", 70000).unwrap();
        assert_eq!(u16::from_be(s4_hi.sin_port), 70000u32 as u16);

        let s4_neg = parse_ip4_addr("127.0.0.1", -1).unwrap();
        assert_eq!(u16::from_be(s4_neg.sin_port), u16::MAX);

        let s6_num_zone = parse_ip6_addr("fe80::1%1", 80).unwrap();
        assert_eq!(s6_num_zone.sin6_scope_id, 0);

        let s6_empty_zone = parse_ip6_addr("fe80::1%", 80).unwrap();
        assert_eq!(s6_empty_zone.sin6_scope_id, 0);
    }
}
