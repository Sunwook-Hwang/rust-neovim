//! Pure Rust IPv4/IPv6 address conversion (`uv_ip4_addr`, `uv_ip4_name`, `uv_ip6_addr`, `uv_ip6_name`).

use core::ffi::{CStr, c_char, c_void};
use core::net::{Ipv4Addr, Ipv6Addr};
use core::ptr;
use std::io::Write;

const EINVAL: i32 = 22;
const ENOSPC: i32 = 28;
const AF_INET: u8 = 2;
#[cfg(target_os = "macos")]
const AF_INET6: u8 = 30;
#[cfg(target_os = "linux")]
const AF_INET6: u16 = 10;

#[cfg(target_os = "macos")]
#[repr(C)]
struct SockaddrIn {
    sin_len: u8,
    sin_family: u8,
    sin_port: u16,
    sin_addr: u32,
    sin_zero: [u8; 8],
}

#[cfg(target_os = "linux")]
#[repr(C)]
struct SockaddrIn {
    sin_family: u16,
    sin_port: u16,
    sin_addr: u32,
    sin_zero: [u8; 8],
}

#[cfg(target_os = "macos")]
#[repr(C)]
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
struct SockaddrIn6 {
    sin6_family: u16,
    sin6_port: u16,
    sin6_flowinfo: u32,
    sin6_addr: [u8; 16],
    sin6_scope_id: u32,
}

use crate::ffi::libc_ext::if_nametoindex;

/// # Safety
/// `ip` must be a valid NUL-terminated string; `addr` must point to properly aligned, writable `sockaddr_in`.
pub(crate) unsafe fn uv_ip4_addr(ip: *const c_char, port: i32, addr: *mut c_void) -> i32 {
    if ip.is_null() || addr.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `ip` is a NUL-terminated C string.
    let Ok(text) = unsafe { CStr::from_ptr(ip) }.to_str() else {
        return -EINVAL;
    };
    let Ok(parsed) = text.parse::<Ipv4Addr>() else {
        return -EINVAL;
    };
    let out = SockaddrIn {
        #[cfg(target_os = "macos")]
        sin_len: core::mem::size_of::<SockaddrIn>() as u8,
        #[cfg(target_os = "macos")]
        sin_family: AF_INET,
        #[cfg(target_os = "linux")]
        sin_family: u16::from(AF_INET),
        sin_port: (port as u16).to_be(),
        sin_addr: u32::from_ne_bytes(parsed.octets()),
        sin_zero: [0; 8],
    };
    // SAFETY: Caller guarantees `addr` is properly aligned and writable for `sockaddr_in`.
    unsafe { addr.cast::<SockaddrIn>().write(out) };
    0
}

/// # Safety
/// `ip` must be a valid NUL-terminated string; `addr` must point to properly aligned, writable `sockaddr_in6`.
pub(crate) unsafe fn uv_ip6_addr(ip: *const c_char, port: i32, addr: *mut c_void) -> i32 {
    if ip.is_null() || addr.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `ip` is a NUL-terminated C string.
    let Ok(text) = unsafe { CStr::from_ptr(ip) }.to_str() else {
        return -EINVAL;
    };
    let (host, scope_id) = match text.split_once('%') {
        Some((h, zone)) => {
            if zone.is_empty() {
                return -EINVAL;
            }
            let Ok(c_zone) = std::ffi::CString::new(zone) else {
                return -EINVAL;
            };
            // Match libuv: resolve interface name first, then fall back to numeric scope ID.
            // SAFETY: `c_zone` is NUL-terminated.
            let idx = unsafe { if_nametoindex(c_zone.as_ptr()) };
            let id = if idx != 0 {
                idx
            } else if let Ok(num) = zone.parse::<u32>() {
                num
            } else {
                return -EINVAL;
            };
            (h, id)
        }
        None => (text, 0),
    };
    let Ok(parsed) = host.parse::<Ipv6Addr>() else {
        return -EINVAL;
    };
    let out = SockaddrIn6 {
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
    };
    // SAFETY: Caller guarantees `addr` is writable for `sockaddr_in6`.
    unsafe { addr.cast::<SockaddrIn6>().write(out) };
    0
}

/// # Safety
/// `src` must point to a readable `sockaddr_in`; `dst` must be writable for `size` bytes.
pub(crate) unsafe fn uv_ip4_name(src: *const c_void, dst: *mut c_char, size: usize) -> i32 {
    if src.is_null() || dst.is_null() || size == 0 {
        return -ENOSPC;
    }
    // SAFETY: Caller guarantees `src` is a valid `sockaddr_in`.
    let sin = unsafe { &*src.cast::<SockaddrIn>() };
    let ip = Ipv4Addr::from(sin.sin_addr.to_ne_bytes());
    let mut tmp = [0u8; 32];
    let mut cur = &mut tmp[..];
    if write!(cur, "{ip}").is_err() {
        return -ENOSPC;
    }
    let written = 32 - cur.len();
    if written + 1 > size {
        return -ENOSPC;
    }
    // SAFETY: `dst` is writable for `size >= written + 1` bytes.
    unsafe {
        ptr::copy_nonoverlapping(tmp.as_ptr(), dst.cast::<u8>(), written);
        *dst.add(written) = 0;
    }
    0
}

/// # Safety
/// `src` must point to a readable `sockaddr_in6`; `dst` must be writable for `size` bytes.
pub(crate) unsafe fn uv_ip6_name(src: *const c_void, dst: *mut c_char, size: usize) -> i32 {
    if src.is_null() || dst.is_null() || size == 0 {
        return -ENOSPC;
    }
    // SAFETY: Caller guarantees `src` is a valid `sockaddr_in6`.
    let sin6 = unsafe { &*src.cast::<SockaddrIn6>() };
    let ip = Ipv6Addr::from(sin6.sin6_addr);
    let mut tmp = [0u8; 64];
    let mut cur = &mut tmp[..];
    if write!(cur, "{ip}").is_err() {
        return -ENOSPC;
    }
    let written = 64 - cur.len();
    if written + 1 > size {
        return -ENOSPC;
    }
    // SAFETY: `dst` is writable for `size >= written + 1` bytes.
    unsafe {
        ptr::copy_nonoverlapping(tmp.as_ptr(), dst.cast::<u8>(), written);
        *dst.add(written) = 0;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip4_and_ip6_roundtrip() {
        let mut s4 = core::mem::MaybeUninit::<SockaddrIn>::zeroed();
        let mut s6 = core::mem::MaybeUninit::<SockaddrIn6>::zeroed();
        let mut buf = [0 as c_char; 64];
        // SAFETY: Buffers are properly sized and aligned.
        unsafe {
            assert_eq!(
                uv_ip4_addr(c"127.0.0.1".as_ptr(), 8080, s4.as_mut_ptr().cast()),
                0
            );
            assert_eq!(u16::from_be(s4.assume_init_ref().sin_port), 8080);
            assert_eq!(
                uv_ip4_name(s4.as_ptr().cast(), buf.as_mut_ptr(), buf.len()),
                0
            );
            assert_eq!(CStr::from_ptr(buf.as_ptr()), c"127.0.0.1");

            assert_eq!(uv_ip6_addr(c"::1".as_ptr(), 443, s6.as_mut_ptr().cast()), 0);
            assert_eq!(u16::from_be(s6.assume_init_ref().sin6_port), 443);
            assert_eq!(
                uv_ip6_name(s6.as_ptr().cast(), buf.as_mut_ptr(), buf.len()),
                0
            );
            assert_eq!(CStr::from_ptr(buf.as_ptr()), c"::1");

            assert_eq!(
                uv_ip4_addr(c"999.0.0.1".as_ptr(), 80, s4.as_mut_ptr().cast()),
                -EINVAL
            );
            // Match libuv C: out-of-range ports wrap via `htons((uint16_t)port)`.
            assert_eq!(
                uv_ip4_addr(c"127.0.0.1".as_ptr(), 70000, s4.as_mut_ptr().cast()),
                0
            );
            assert_eq!(u16::from_be(s4.assume_init_ref().sin_port), 70000u32 as u16);
            assert_eq!(
                uv_ip4_addr(c"127.0.0.1".as_ptr(), -1, s4.as_mut_ptr().cast()),
                0
            );
            assert_eq!(u16::from_be(s4.assume_init_ref().sin_port), u16::MAX);
            assert_eq!(
                uv_ip6_addr(c"fe80::1%1".as_ptr(), 80, s6.as_mut_ptr().cast()),
                0
            );
            assert_eq!(s6.assume_init_ref().sin6_scope_id, 1);
            assert_eq!(
                uv_ip6_addr(c"fe80::1%".as_ptr(), 80, s6.as_mut_ptr().cast()),
                -EINVAL
            );
        }
    }
}
