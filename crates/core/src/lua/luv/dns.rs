//! Rust `luv` DNS resolution (`uv.getaddrinfo`, `uv.getnameinfo`), matching `luv 1.52.1-0/src/dns.c`.

use core::ffi::{CStr, c_char, c_void};
use core::mem::MaybeUninit;
use core::ptr;

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

use super::posix as libc;
use super::{Method, NOREF, ReqKind, context, error, push_status, req};

const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;

#[repr(C)]
struct UvReqHeader {
    data: *mut c_void,
    kind: i32,
    _pad: u32,
    reserved: [*mut c_void; 6],
}

#[repr(C)]
struct UvWorkInner {
    fields: [*mut c_void; 5],
}

#[repr(C)]
pub(super) struct UvGetAddrInfo {
    req: UvReqHeader,
    loop_: *mut c_void,
    work_req: UvWorkInner,
    cb: *mut c_void,
    hints: *mut libc::addrinfo,
    hostname: *mut c_char,
    service: *mut c_char,
    pub(super) addrinfo: *mut libc::addrinfo,
    retcode: i32,
}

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

pub(super) const FUNCTIONS: &[Method] = &[
    (c"getaddrinfo", luv_getaddrinfo),
    (c"getnameinfo", luv_getnameinfo),
];

/// Register DNS module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        super::register_functions(l, FUNCTIONS);
    }
}

pub(super) fn af_string_to_num(s: &[u8]) -> i32 {
    match s {
        b"inet" => libc::AF_INET,
        b"inet6" => libc::AF_INET6,
        b"unix" => libc::AF_UNIX,
        b"ipx" => libc::AF_IPX,
        b"appletalk" => libc::AF_APPLETALK,
        #[cfg(target_os = "linux")]
        b"packet" => 17,
        #[cfg(target_os = "linux")]
        b"atmpvc" => 8,
        #[cfg(target_os = "linux")]
        b"ax25" => 3,
        #[cfg(target_os = "linux")]
        b"x25" => 9,
        #[cfg(target_os = "linux")]
        b"netlink" => 16,
        _ => libc::AF_UNSPEC,
    }
}

fn sock_string_to_num(s: &[u8]) -> i32 {
    match s {
        b"stream" => libc::SOCK_STREAM,
        b"dgram" => libc::SOCK_DGRAM,
        b"raw" => libc::SOCK_RAW,
        b"rdm" => libc::SOCK_RDM,
        b"seqpacket" => libc::SOCK_SEQPACKET,
        _ => 0,
    }
}

fn proto_string_to_num(s: &[u8]) -> i32 {
    match s {
        b"ip" => libc::IPPROTO_IP,
        b"icmp" => libc::IPPROTO_ICMP,
        b"tcp" => libc::IPPROTO_TCP,
        b"udp" => libc::IPPROTO_UDP,
        _ => -1,
    }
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

unsafe extern "C-unwind" fn luv_getaddrinfo(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let mut len = 0usize;
        let node: *const u8 = if luajit::lua_type(l, 1) <= 0 {
            ptr::null()
        } else {
            super::check_address_string(l, 1)
        };
        let mut service: *const u8 = if luajit::lua_type(l, 2) <= 0 {
            ptr::null()
        } else {
            super::check_address_string(l, 2)
        };

        let mut hints = MaybeUninit::<libc::addrinfo>::zeroed().assume_init();
        let has_hints = if luajit::lua_type(l, 3) <= 0 {
            false
        } else {
            luajit::luaL_checktype(l, 3, LUA_TTABLE);
            true
        };

        if has_hints {
            // family
            luajit::lua_getfield(l, 3, c"family".as_ptr().cast());
            match luajit::lua_type(l, -1) {
                LUA_TNUMBER => hints.ai_family = luajit::lua_tointeger(l, -1) as i32,
                LUA_TSTRING => {
                    let p = luajit::lua_tolstring(l, -1, &mut len);
                    hints.ai_family = af_string_to_num(core::slice::from_raw_parts(p, len));
                }
                t if t <= 0 => hints.ai_family = libc::AF_UNSPEC,
                _ => {
                    luajit::luaL_argerror(
                        l,
                        3,
                        c"family hint must be string if set".as_ptr().cast(),
                    );
                    return 0;
                }
            }
            luajit::lua_settop(l, -2);

            // socktype
            luajit::lua_getfield(l, 3, c"socktype".as_ptr().cast());
            match luajit::lua_type(l, -1) {
                LUA_TNUMBER => hints.ai_socktype = luajit::lua_tointeger(l, -1) as i32,
                LUA_TSTRING => {
                    let p = luajit::lua_tolstring(l, -1, &mut len);
                    hints.ai_socktype = sock_string_to_num(core::slice::from_raw_parts(p, len));
                }
                t if t <= 0 => {}
                _ => {
                    luajit::luaL_argerror(
                        l,
                        3,
                        c"socktype hint must be string if set".as_ptr().cast(),
                    );
                    return 0;
                }
            }
            luajit::lua_settop(l, -2);

            // protocol
            luajit::lua_getfield(l, 3, c"protocol".as_ptr().cast());
            match luajit::lua_type(l, -1) {
                LUA_TNUMBER => hints.ai_protocol = luajit::lua_tointeger(l, -1) as i32,
                LUA_TSTRING => {
                    let p = luajit::lua_tolstring(l, -1, &mut len);
                    let proto = proto_string_to_num(core::slice::from_raw_parts(p, len));
                    if proto < 0 {
                        luajit::luaL_argerror(l, 3, c"invalid protocol".as_ptr().cast());
                        return 0;
                    }
                    hints.ai_protocol = proto;
                }
                t if t <= 0 => {}
                _ => {
                    luajit::luaL_argerror(
                        l,
                        3,
                        c"protocol hint must be string if set".as_ptr().cast(),
                    );
                    return 0;
                }
            }
            luajit::lua_settop(l, -2);

            // boolean flags
            for (field, flag) in [
                (c"addrconfig", libc::AI_ADDRCONFIG),
                (c"v4mapped", libc::AI_V4MAPPED),
                (c"all", libc::AI_ALL),
                (c"numerichost", libc::AI_NUMERICHOST),
                (c"passive", libc::AI_PASSIVE),
                (c"canonname", libc::AI_CANONNAME),
            ] {
                luajit::lua_getfield(l, 3, field.as_ptr().cast());
                if luajit::lua_toboolean(l, -1) != 0 {
                    hints.ai_flags |= flag;
                }
                luajit::lua_settop(l, -2);
            }

            luajit::lua_getfield(l, 3, c"numericserv".as_ptr().cast());
            if luajit::lua_toboolean(l, -1) != 0 {
                hints.ai_flags |= libc::AI_NUMERICSERV;
                if service.is_null() {
                    service = c"00".as_ptr().cast();
                }
            }
            luajit::lua_settop(l, -2);
        }

        let hints_ptr: *const c_void = if has_hints {
            (&raw const hints).cast()
        } else {
            ptr::null()
        };
        let cb_ref = req::continuation(l, 4);
        let raw_req = req::alloc(l, ctx, ReqKind::GetAddrInfo, cb_ref);
        let cb = if cb_ref == NOREF {
            ptr::null()
        } else {
            getaddrinfo_cb as *const c_void
        };
        let ret = libuv::uv_getaddrinfo((*ctx).loop_, raw_req, cb, node, service, hints_ptr);
        if ret < 0 {
            let data = req::detach(raw_req);
            req::cleanup(l, data);
            luajit::lua_settop(l, -2);
            return error(l, ret);
        }
        if cb_ref == NOREF {
            let ai = (*raw_req.cast::<UvGetAddrInfo>()).addrinfo;
            let data = req::detach(raw_req);
            luajit::lua_settop(l, -2);
            push_addrinfo_list(l, ai);
            if !ai.is_null() {
                libuv::uv_freeaddrinfo(ai.cast());
            }
            req::cleanup(l, data);
        }
        1
    }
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

unsafe extern "C-unwind" fn luv_getnameinfo(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; arg 1 is a table `{ ip?, port?, family? }`.
    unsafe {
        let ctx = context(l);
        luajit::luaL_checktype(l, 1, LUA_TTABLE);
        let mut storage = MaybeUninit::<libc::sockaddr_storage>::zeroed().assume_init();
        let mut len = 0usize;

        luajit::lua_getfield(l, 1, c"ip".as_ptr().cast());
        let ip: *const c_char = match luajit::lua_type(l, -1) {
            LUA_TSTRING => luajit::lua_tolstring(l, -1, &mut len).cast(),
            t if t <= 0 => ptr::null(),
            _ => {
                luajit::luaL_argerror(l, 1, c"ip property must be string if set".as_ptr().cast());
                return 0;
            }
        };
        luajit::lua_settop(l, -2);

        luajit::lua_getfield(l, 1, c"port".as_ptr().cast());
        let port = match luajit::lua_type(l, -1) {
            LUA_TNUMBER => luajit::lua_tointeger(l, -1) as i32,
            t if t <= 0 => 0,
            _ => {
                luajit::luaL_argerror(
                    l,
                    1,
                    c"port property must be integer if set".as_ptr().cast(),
                );
                return 0;
            }
        };
        luajit::lua_settop(l, -2);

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
                luajit::luaL_argerror(l, 1, c"Invalid ip address or port".as_ptr().cast());
                return 0;
            }
        }

        luajit::lua_getfield(l, 1, c"family".as_ptr().cast());
        match luajit::lua_type(l, -1) {
            LUA_TNUMBER => storage.ss_family = luajit::lua_tointeger(l, -1) as _,
            LUA_TSTRING => {
                let p = luajit::lua_tolstring(l, -1, &mut len);
                storage.ss_family = af_string_to_num(core::slice::from_raw_parts(p, len)) as _;
            }
            t if t <= 0 => {}
            _ => {
                luajit::luaL_argerror(l, 1, c"family must be string if set".as_ptr().cast());
                return 0;
            }
        }
        luajit::lua_settop(l, -2);

        let cb_ref = req::continuation(l, 2);
        let raw_req = req::alloc(l, ctx, ReqKind::GetNameInfo, cb_ref);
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
            req::cleanup(l, data);
            luajit::lua_settop(l, -2);
            return error(l, ret);
        }
        if cb_ref == NOREF {
            let gni = &*raw_req.cast::<UvGetNameInfo>();
            let data = req::detach(raw_req);
            luajit::lua_settop(l, -2);
            luajit::lua_pushstring(l, gni.host.as_ptr().cast());
            luajit::lua_pushstring(l, gni.service.as_ptr().cast());
            req::cleanup(l, data);
            return 2;
        }
        1
    }
}
