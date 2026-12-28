//! Rust `luv` DNS resolution (`uv.getaddrinfo`, `uv.getnameinfo`), matching `luv 1.52.1-0/src/dns.c`.

use core::ffi::{CStr, c_char, c_void};
use core::ptr::{self, NonNull};

use crate::runtime_rs::uv::luv_req::{UvReqHeader, UvWorkInner};

use super::native::{self, Done, OnAddresses, OnName, Text};
use super::posix as libc;
use super::request::AddressList;
use super::{LuvStack, NOREF, ReqKind, SafeMethod, context, req};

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

/// Push a table of the addresses in `list`.
#[inline(never)]
fn push_addrinfo_list(s: LuvStack, list: Option<&AddressList>) {
    s.create_table(0, 0);
    let mut idx = 1i32;
    for ai in list.into_iter().flat_map(AddressList::iter) {
        let Some(storage) = socket_address(ai) else {
            continue;
        };
        let mut ip_buf = [0u8; 64];
        if let Ok((fam, ip_len, port)) = super::tcp::format_sockaddr_storage(&storage, &mut ip_buf)
        {
            s.create_table(0, 6);
            s.set_str_field(c"family", fam.to_bytes());
            s.set_str_field(c"addr", &ip_buf[..ip_len]);
            if port != 0 {
                s.set_int_field(c"port", port as isize);
            }
            if let Some(st_name) = sock_num_to_string(ai.ai_socktype) {
                s.set_str_field(c"socktype", st_name.to_bytes());
            }
            if let Some(proto_name) = proto_num_to_string(ai.ai_protocol) {
                s.set_str_field(c"protocol", proto_name.to_bytes());
            }
            if !ai.ai_canonname.is_null() {
                // SAFETY: text with a NUL, which lives as long as the list.
                let name = unsafe { CStr::from_ptr(ai.ai_canonname) };
                s.set_str_field(c"canonname", name.to_bytes());
            }
            s.raw_seti(-2, idx);
            idx += 1;
        }
    }
}

/// The IPv4 or IPv6 address of `ai`.
fn socket_address(ai: &libc::addrinfo) -> Option<libc::sockaddr_storage> {
    let is_ip = ai.ai_family == libc::AF_INET || ai.ai_family == libc::AF_INET6;
    let from = NonNull::new(ai.ai_addr).filter(|_| is_ip)?;
    let mut storage = libc::sockaddr_storage::default();
    let len = super::udp::sockaddr_copy_len(ai.ai_family);
    // SAFETY: getaddrinfo gives an address of the size of its family, at most that of `storage`.
    unsafe { ptr::copy_nonoverlapping(from.as_ptr().cast(), (&raw mut storage).cast::<u8>(), len) };
    Some(storage)
}

extern "C-unwind" fn getaddrinfo_cb(r: Done<'_>, status: i32, list: Option<AddressList>) {
    let Some(data) = req::ReqData::finished(&r) else {
        return;
    };
    let ctx = data.ctx();
    let s = ctx.state;
    let nargs = if status < 0 {
        s.push_status(status);
        1
    } else {
        s.push_nil();
        push_addrinfo_list(s, list.as_ref());
        2
    };
    data.fulfill_with(ctx, nargs);
    data.detach();
    data.cleanup(s);
}

fn parse_addrinfo_hints(s: LuvStack, hints: &mut libc::addrinfo) -> bool {
    // family
    s.get_field(3, c"family");
    match s.type_at(-1) {
        _ if s.is_number(-1) => hints.ai_family = s.to_integer(-1) as i32,
        LUA_TSTRING => hints.ai_family = af_string_to_num(s.c_bytes_at(-1)),
        t if t <= 0 => hints.ai_family = libc::AF_UNSPEC,
        _ => s.arg_error(3, c"family hint must be string if set"),
    }
    s.set_top(-2);

    // socktype
    s.get_field(3, c"socktype");
    match s.type_at(-1) {
        _ if s.is_number(-1) => hints.ai_socktype = s.to_integer(-1) as i32,
        LUA_TSTRING => hints.ai_socktype = sock_string_to_num(s.c_bytes_at(-1)),
        t if t <= 0 => {}
        _ => s.arg_error(3, c"socktype hint must be string if set"),
    }
    s.set_top(-2);

    // protocol
    s.get_field(3, c"protocol");
    match s.type_at(-1) {
        _ if s.is_number(-1) => hints.ai_protocol = s.to_integer(-1) as i32,
        LUA_TSTRING => {
            let proto = proto_string_to_num(s.c_bytes_at(-1));
            if proto < 0 {
                s.arg_error_bytes(3, &[b"invalid protocol: ", s.c_bytes_at(-1)]);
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
    let optional_string = |idx| (s.type_at(idx) > 0).then(|| Text::from(s.check_cstr(idx)));
    let node = optional_string(1);
    let mut service = optional_string(2);
    let has_hints = if s.type_at(3) <= 0 {
        false
    } else {
        s.check_type(3, LUA_TTABLE);
        true
    };
    let mut hints = libc::addrinfo::default();
    let numericserv = if has_hints {
        parse_addrinfo_hints(s, &mut hints)
    } else {
        false
    };
    let loop_ = context(s).get().open_loop(s);
    if numericserv && service.is_none() {
        service = Some(c"00".into());
    }
    let hints = has_hints.then_some(&hints);
    let cb_ref = req::continuation(s, 4);
    let r = req::alloc(s, ReqKind::GetAddrInfo, cb_ref);
    let cb = (cb_ref != NOREF).then_some(getaddrinfo_cb as OnAddresses);
    let ret = r.request.run(cb, |r, hook| {
        native::uv_getaddrinfo(loop_, r, hook, node, service, hints)
    });
    if ret < 0 {
        return req::finish_submit(s, &r, ret);
    }
    if cb_ref == NOREF {
        r.detach();
        s.set_top(-2);
        push_addrinfo_list(s, r.request.take_addresses().as_ref());
        r.cleanup(s);
    }
    1
}

extern "C-unwind" fn getnameinfo_cb(
    r: Done<'_>,
    status: i32,
    hostname: Option<Text<'_>>,
    service: Option<Text<'_>>,
) {
    let Some(data) = req::ReqData::finished(&r) else {
        return;
    };
    let ctx = data.ctx();
    let s = ctx.state;
    let nargs = if status < 0 {
        s.push_status(status);
        1
    } else {
        s.push_nil();
        for text in [hostname, service] {
            match text {
                Some(text) => s.push_bytes(text.to_bytes()),
                None => s.push_nil(),
            }
        }
        3
    };
    data.fulfill_with(ctx, nargs);
    data.detach();
    data.cleanup(s);
}

fn luv_getnameinfo(s: LuvStack) -> i32 {
    s.check_type(1, LUA_TTABLE);
    s.get_field(1, c"ip");
    if s.type_at(-1) > 0 && !s.is_string(-1) {
        s.arg_error(1, c"ip property must be string if set");
    }
    // The address stays on the stack, at index `ip`, until it is parsed.
    let ip = s.get_top();
    s.get_field(1, c"port");
    let port = match s.type_at(-1) {
        _ if s.is_number(-1) => s.to_integer(-1) as i32,
        t if t <= 0 => 0,
        _ => s.arg_error(1, c"port property must be integer if set"),
    };
    let has_ip = s.is_string(ip);
    let mut storage = if has_ip || port != 0 {
        let text = if has_ip { s.c_bytes_at(ip) } else { b"0.0.0.0" };
        std::ffi::CString::new(text)
            .ok()
            .and_then(|text| super::tcp::parse_address_storage(&text, port))
            .unwrap_or_else(|| s.arg_error(1, c"Invalid ip address or port"))
    } else {
        libc::sockaddr_storage::default()
    };
    s.set_top(ip - 1);

    s.get_field(1, c"family");
    let explicit_family = match s.type_at(-1) {
        _ if s.is_number(-1) => Some(s.to_integer(-1) as i32),
        LUA_TSTRING => Some(af_string_to_num(s.c_bytes_at(-1))),
        t if t <= 0 => None,
        _ => s.arg_error(1, c"family must be string if set"),
    };
    s.set_top(-2);
    if let Some(fam) = explicit_family {
        storage.ss_family = fam as _;
    }

    let loop_ = context(s).get().open_loop(s);
    let cb_ref = req::continuation(s, 2);
    let r = req::alloc(s, ReqKind::GetNameInfo, cb_ref);
    let cb = (cb_ref != NOREF).then_some(getnameinfo_cb as OnName);
    let status = r.request.run(cb, |r, hook| {
        native::uv_getnameinfo(loop_, r, hook, &storage, 0)
    });
    if status < 0 {
        return req::finish_submit(s, &r, status);
    }
    if cb_ref == NOREF {
        r.detach();
        s.set_top(-2);
        let info = r.request.names();
        for text in info
            .map(|info| [&info.host[..], &info.service[..]])
            .into_iter()
            .flatten()
        {
            let bytes = text.iter().map(|&c| c as u8).take_while(|&c| c != 0);
            s.push_bytes(&bytes.collect::<Vec<_>>());
        }
        r.cleanup(s);
        return 2;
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
