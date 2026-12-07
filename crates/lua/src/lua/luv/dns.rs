//! Rust `luv` DNS resolution (`uv.getaddrinfo`, `uv.getnameinfo`), matching `luv 1.52.1-0/src/dns.c`.

use core::ffi::{CStr, c_char, c_void};
use core::mem::MaybeUninit;
use core::ptr;

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;
use crate::runtime_rs::uv::luv_req::{UvGetAddrInfo, UvReqHeader, UvWorkInner};

use super::posix as libc;
use super::{LuvStack, NOREF, ReqKind, SafeMethod, context, push_status, req};

const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;

#[repr(C)]
pub(super) struct UvGetNameInfo {
    req: UvReqHeader,
    loop_: *mut c_void,
    work_req: UvWorkInner,
    cb: *mut c_void,
    storage: libc::sockaddr_storage,
    flags: i32,
    pub(super) host: [c_char; 1025],
    pub(super) service: [c_char; 32],
    retcode: i32,
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"getaddrinfo", luv_getaddrinfo),
    (c"getnameinfo", luv_getnameinfo),
];

/// Register DNS module functions.
///
pub(super) fn af_string_to_num(s: &[u8]) -> i32 {
    super::tcp::parse_address_family(s).unwrap_or(libc::AF_UNSPEC)
}

fn sock_string_to_num(s: &[u8]) -> i32 {
    super::tcp::parse_socket_type(s).unwrap_or(0)
}

fn proto_string_to_num(s: &[u8]) -> i32 {
    super::tcp::parse_ip_protocol(s).unwrap_or(-1)
}

fn sock_num_to_string(socktype: i32) -> Option<&'static CStr> {
    match socktype {
        x if x == libc::SOCK_STREAM => Some(c"stream"),
        x if x == libc::SOCK_DGRAM => Some(c"dgram"),
        x if x == libc::SOCK_RAW => Some(c"raw"),
        x if x == libc::SOCK_RDM => Some(c"rdm"),
        x if x == libc::SOCK_SEQPACKET => Some(c"seqpacket"),
        _ => None,
    }
}

fn proto_num_to_string(protocol: i32) -> Option<&'static CStr> {
    match protocol {
        x if x == libc::IPPROTO_IP => Some(c"ip"),
        x if x == libc::IPPROTO_ICMP => Some(c"icmp"),
        x if x == libc::IPPROTO_TCP => Some(c"tcp"),
        x if x == libc::IPPROTO_UDP => Some(c"udp"),
        _ => None,
    }
}

#[inline(never)]
unsafe fn push_addrinfo_list(l: *mut State, mut res: *mut libc::addrinfo) {
    // SAFETY: `res` is a libuv-owned `addrinfo` linked list valid until `uv_freeaddrinfo`.
    unsafe {
        luajit::lua_createtable(l, 0, 0);
        let mut idx = 1i32;
        while !res.is_null() {
            let ai = &*res;
            if !ai.ai_addr.is_null()
                && (ai.ai_family == libc::AF_INET || ai.ai_family == libc::AF_INET6)
            {
                let mut ip_buf = [0u8; 64];
                let (fam, port, st): (&CStr, u16, i32) = if ai.ai_family == libc::AF_INET {
                    let sin = &*ai.ai_addr.cast::<libc::sockaddr_in>();
                    let s = libuv::uv_ip4_name(
                        ai.ai_addr.cast(),
                        ip_buf.as_mut_ptr().cast(),
                        ip_buf.len(),
                    );
                    (c"inet", u16::from_be(sin.sin_port), s)
                } else {
                    let sin6 = &*ai.ai_addr.cast::<libc::sockaddr_in6>();
                    let s = libuv::uv_ip6_name(
                        ai.ai_addr.cast(),
                        ip_buf.as_mut_ptr().cast(),
                        ip_buf.len(),
                    );
                    (c"inet6", u16::from_be(sin6.sin6_port), s)
                };
                if st == 0 {
                    luajit::lua_createtable(l, 0, 6);
                    luajit::lua_pushstring(l, fam.as_ptr().cast());
                    luajit::lua_setfield(l, -2, c"family".as_ptr().cast());
                    luajit::lua_pushstring(l, ip_buf.as_ptr());
                    luajit::lua_setfield(l, -2, c"addr".as_ptr().cast());
                    if port != 0 {
                        luajit::lua_pushinteger(l, port as isize);
                        luajit::lua_setfield(l, -2, c"port".as_ptr().cast());
                    }
                    if let Some(st_name) = sock_num_to_string(ai.ai_socktype) {
                        luajit::lua_pushstring(l, st_name.as_ptr().cast());
                        luajit::lua_setfield(l, -2, c"socktype".as_ptr().cast());
                    }
                    if let Some(proto_name) = proto_num_to_string(ai.ai_protocol) {
                        luajit::lua_pushstring(l, proto_name.as_ptr().cast());
                        luajit::lua_setfield(l, -2, c"protocol".as_ptr().cast());
                    }
                    if !ai.ai_canonname.is_null() {
                        luajit::lua_pushstring(l, ai.ai_canonname.cast());
                        luajit::lua_setfield(l, -2, c"canonname".as_ptr().cast());
                    }
                    luajit::lua_rawseti(l, -2, idx);
                    idx += 1;
                }
            }
            res = ai.ai_next;
        }
    }
}

unsafe extern "C" fn getaddrinfo_cb(raw_req: *mut c_void, status: i32, res: *mut c_void) {
    // SAFETY: `raw_req` was created by `req::alloc`; `res` is freed via `uv_freeaddrinfo`.
    unsafe {
        let data = req::data(raw_req);
        if data.is_null() {
            if !res.is_null() {
                libuv::uv_freeaddrinfo(res);
            }
            return;
        }
        let l = (*(*data).ctx).state;
        let nargs = if status < 0 {
            push_status(l, status);
            1
        } else {
            luajit::lua_pushnil(l);
            push_addrinfo_list(l, res.cast::<libc::addrinfo>());
            2
        };
        req::fulfill(l, data, nargs);
        req::detach(raw_req);
        req::cleanup(l, data);
        if !res.is_null() {
            libuv::uv_freeaddrinfo(res);
        }
    }
}

fn parse_addrinfo_hints(s: LuvStack, hints: &mut libc::addrinfo) -> bool {
    // family
    s.get_field(3, c"family");
    match s.type_at(-1) {
        LUA_TNUMBER => hints.ai_family = s.to_integer(-1) as i32,
        LUA_TSTRING => hints.ai_family = af_string_to_num(s.bytes_at(-1)),
        t if t <= 0 => hints.ai_family = libc::AF_UNSPEC,
        _ => s.arg_error(3, c"family hint must be string if set"),
    }
    s.set_top(-2);

    // socktype
    s.get_field(3, c"socktype");
    match s.type_at(-1) {
        LUA_TNUMBER => hints.ai_socktype = s.to_integer(-1) as i32,
        LUA_TSTRING => hints.ai_socktype = sock_string_to_num(s.bytes_at(-1)),
        t if t <= 0 => {}
        _ => s.arg_error(3, c"socktype hint must be string if set"),
    }
    s.set_top(-2);

    // protocol
    s.get_field(3, c"protocol");
    match s.type_at(-1) {
        LUA_TNUMBER => hints.ai_protocol = s.to_integer(-1) as i32,
        LUA_TSTRING => {
            let proto = proto_string_to_num(s.bytes_at(-1));
            if proto < 0 {
                s.arg_error(3, c"invalid protocol");
            }
            hints.ai_protocol = proto;
        }
        t if t <= 0 => {}
        _ => s.arg_error(3, c"protocol hint must be string if set"),
    }
    s.set_top(-2);

    // boolean flags
    for (field, flag) in [
        (c"addrconfig", libc::AI_ADDRCONFIG),
        (c"v4mapped", libc::AI_V4MAPPED),
        (c"all", libc::AI_ALL),
        (c"numerichost", libc::AI_NUMERICHOST),
        (c"passive", libc::AI_PASSIVE),
        (c"canonname", libc::AI_CANONNAME),
    ] {
        s.get_field(3, field);
        if s.to_bool(-1) {
            hints.ai_flags |= flag;
        }
        s.set_top(-2);
    }

    s.get_field(3, c"numericserv");
    let numericserv = s.to_bool(-1);
    if numericserv {
        hints.ai_flags |= libc::AI_NUMERICSERV;
    }
    s.set_top(-2);
    numericserv
}

fn luv_getaddrinfo(s: LuvStack) -> i32 {
    let has_hints = if s.type_at(3) <= 0 {
        false
    } else {
        s.check_type(3, LUA_TTABLE);
        true
    };
    // SAFETY: `libc::addrinfo` is a POD C struct valid when zero-initialized.
    let mut hints = unsafe { MaybeUninit::<libc::addrinfo>::zeroed().assume_init() };
    let numericserv = if has_hints {
        parse_addrinfo_hints(s, &mut hints)
    } else {
        false
    };
    // SAFETY: `s.raw()` is a live Lua state; `node`/`service` are rooted on the stack.
    unsafe {
        let ctx = context(s.raw());
        let node: *const u8 = if s.type_at(1) <= 0 {
            ptr::null()
        } else {
            super::check_address_string(s.raw(), 1)
        };
        let mut service: *const u8 = if s.type_at(2) <= 0 {
            ptr::null()
        } else {
            super::check_address_string(s.raw(), 2)
        };
        if numericserv && service.is_null() {
            service = c"00".as_ptr().cast();
        }
        let hints_ptr: *const c_void = if has_hints {
            (&raw const hints).cast()
        } else {
            ptr::null()
        };
        let cb_ref = req::continuation(s.raw(), 4);
        let raw_req = req::alloc(s.raw(), ctx, ReqKind::GetAddrInfo, cb_ref);
        let cb = if cb_ref == NOREF {
            ptr::null()
        } else {
            getaddrinfo_cb as *const c_void
        };
        let ret = libuv::uv_getaddrinfo((*ctx).loop_, raw_req, cb, node, service, hints_ptr);
        if ret < 0 {
            let data = req::detach(raw_req);
            req::cleanup(s.raw(), data);
            s.set_top(-2);
            return s.push_error(ret);
        }
        if cb_ref == NOREF {
            let ai = (*raw_req.cast::<UvGetAddrInfo>()).addrinfo;
            let data = req::detach(raw_req);
            s.set_top(-2);
            push_addrinfo_list(s.raw(), ai.cast());
            if !ai.is_null() {
                libuv::uv_freeaddrinfo(ai.cast());
            }
            req::cleanup(s.raw(), data);
        }
    }
    1
}

unsafe extern "C" fn getnameinfo_cb(
    raw_req: *mut c_void,
    status: i32,
    hostname: *const c_char,
    service: *const c_char,
) {
    // SAFETY: `raw_req` was created by `req::alloc` in `luv_getnameinfo`.
    unsafe {
        let data = req::data(raw_req);
        if data.is_null() {
            return;
        }
        let l = (*(*data).ctx).state;
        let nargs = if status < 0 {
            push_status(l, status);
            1
        } else {
            luajit::lua_pushnil(l);
            if hostname.is_null() {
                luajit::lua_pushnil(l);
            } else {
                luajit::lua_pushstring(l, hostname.cast());
            }
            if service.is_null() {
                luajit::lua_pushnil(l);
            } else {
                luajit::lua_pushstring(l, service.cast());
            }
            3
        };
        req::fulfill(l, data, nargs);
        req::detach(raw_req);
        req::cleanup(l, data);
    }
}

fn luv_getnameinfo(s: LuvStack) -> i32 {
    s.check_type(1, LUA_TTABLE);
    s.get_field(1, c"port");
    let port = match s.type_at(-1) {
        LUA_TNUMBER => s.to_integer(-1) as i32,
        t if t <= 0 => 0,
        _ => s.arg_error(1, c"port property must be integer if set"),
    };
    s.set_top(-2);

    s.get_field(1, c"family");
    let explicit_family = match s.type_at(-1) {
        LUA_TNUMBER => Some(s.to_integer(-1) as i32),
        LUA_TSTRING => Some(af_string_to_num(s.bytes_at(-1))),
        t if t <= 0 => None,
        _ => s.arg_error(1, c"family must be string if set"),
    };
    s.set_top(-2);

    // SAFETY: `s.raw()` is a live Lua state; arg 1 is a validated table.
    unsafe {
        let ctx = context(s.raw());
        let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed().assume_init();
        let mut len = 0usize;

        s.get_field(1, c"ip");
        let ip: *const c_char = match s.type_at(-1) {
            LUA_TSTRING => luajit::lua_tolstring(s.raw(), -1, &mut len).cast(),
            t if t <= 0 => ptr::null(),
            _ => s.arg_error(1, c"ip property must be string if set"),
        };
        s.set_top(-2);

        if !ip.is_null() || port != 0 {
            let ip_c = if ip.is_null() {
                c"0.0.0.0".as_ptr()
            } else {
                ip
            };
            if libuv::uv_ip4_addr(ip_c, port, (&raw mut storage).cast()) == 0 {
                storage.ss_family = libc::AF_INET as _;
            } else if libuv::uv_ip6_addr(ip_c, port, (&raw mut storage).cast()) == 0 {
                storage.ss_family = libc::AF_INET6 as _;
            } else {
                s.arg_error(1, c"Invalid ip address or port");
            }
        }
        if let Some(fam) = explicit_family {
            storage.ss_family = fam as _;
        }

        let cb_ref = req::continuation(s.raw(), 2);
        let raw_req = req::alloc(s.raw(), ctx, ReqKind::GetNameInfo, cb_ref);
        let cb = if cb_ref == NOREF {
            None
        } else {
            Some(
                getnameinfo_cb
                    as unsafe extern "C" fn(*mut c_void, i32, *const c_char, *const c_char),
            )
        };
        let ret = libuv::uv_getnameinfo((*ctx).loop_, raw_req, cb, (&raw const storage).cast(), 0);
        if ret < 0 {
            let data = req::detach(raw_req);
            req::cleanup(s.raw(), data);
            s.set_top(-2);
            return s.push_error(ret);
        }
        if cb_ref == NOREF {
            let gni = &*raw_req.cast::<UvGetNameInfo>();
            let data = req::detach(raw_req);
            s.set_top(-2);
            luajit::lua_pushstring(s.raw(), gni.host.as_ptr().cast());
            luajit::lua_pushstring(s.raw(), gni.service.as_ptr().cast());
            req::cleanup(s.raw(), data);
            return 2;
        }
    }
    1
}

#[cfg(test)]
mod dns_safe_tests {
    use super::{
        af_string_to_num, libc, proto_num_to_string, proto_string_to_num, sock_num_to_string,
        sock_string_to_num,
    };

    #[test]
    fn dns_string_and_numeric_converters_roundtrip() {
        assert_eq!(af_string_to_num(b"inet"), libc::AF_INET);
        assert_eq!(af_string_to_num(b"inet6"), libc::AF_INET6);
        assert_eq!(af_string_to_num(b"unknown"), libc::AF_UNSPEC);

        assert_eq!(sock_string_to_num(b"stream"), libc::SOCK_STREAM);
        assert_eq!(sock_string_to_num(b"dgram"), libc::SOCK_DGRAM);
        assert_eq!(sock_string_to_num(b"unknown"), 0);
        assert_eq!(sock_num_to_string(libc::SOCK_STREAM), Some(c"stream"));
        assert_eq!(sock_num_to_string(-999), None);

        assert_eq!(proto_string_to_num(b"tcp"), libc::IPPROTO_TCP);
        assert_eq!(proto_string_to_num(b"udp"), libc::IPPROTO_UDP);
        assert_eq!(proto_string_to_num(b"unknown"), -1);
        assert_eq!(proto_num_to_string(libc::IPPROTO_TCP), Some(c"tcp"));
        assert_eq!(proto_num_to_string(-999), None);
    }
}
