//! Rust `luv` UDP handle (`uv_udp`).

use super::posix as libc;
use core::mem::ManuallyDrop;
use core::mem::size_of;

use crate::runtime_rs::uv::luv_stream::Buffer;

use super::handle::{HandleData, HandleExtra};
use super::native::{self as uv, Address, Native, Text, Udp};
use super::tcp::{bind_sockaddr, check_address, push_sockaddr, query_sockname};
use super::{CallbackSlot, LuvStack, ReqKind, SafeMethod, handle, req, stream};

const UDP_PARTIAL: u32 = 2;
const UDP_MMSG_CHUNK: u32 = 8;
const UDP_MMSG_FREE: u32 = 16;
const UDP_RECVMMSG: u32 = 256;

/// Pure Safe Rust byte length to copy for an IPv4 or IPv6 `sockaddr`.
pub fn sockaddr_copy_len(sa_family: i32) -> usize {
    if sa_family == libc::AF_INET6 {
        size_of::<libc::sockaddr_in6>()
    } else {
        size_of::<libc::sockaddr_in>()
    }
}

/// Pure Safe Rust check for whether a UDP receive buffer should be freed immediately.
pub fn udp_recv_should_free_buf(flags: u32) -> bool {
    flags & UDP_MMSG_CHUNK == 0
}

/// Pure Safe Rust flag composition for `uv_udp_init_ex`.
pub fn udp_init_flags(family: u32, mmsgs: i32) -> u32 {
    if mmsgs > 1 {
        family | UDP_RECVMMSG
    } else {
        family
    }
}

/// Pure Safe Rust receive buffer size for `recvmmsg` batching.
pub fn udp_mmsg_alloc_len(count: usize) -> usize {
    (64 * 1024_usize).saturating_mul(count)
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_udp", luv_new_udp),
    (c"udp_open", luv_udp_open),
    (c"udp_bind", luv_udp_bind),
    (c"udp_connect", luv_udp_connect),
    (c"udp_getsockname", luv_udp_getsockname),
    (c"udp_getpeername", luv_udp_getpeername),
    (c"udp_set_membership", luv_udp_set_membership),
    (c"udp_set_source_membership", luv_udp_set_source_membership),
    (c"udp_set_multicast_loop", luv_udp_set_multicast_loop),
    (c"udp_set_multicast_ttl", luv_udp_set_multicast_ttl),
    (
        c"udp_set_multicast_interface",
        luv_udp_set_multicast_interface,
    ),
    (c"udp_set_broadcast", luv_udp_set_broadcast),
    (c"udp_set_ttl", luv_udp_set_ttl),
    (c"udp_send", luv_udp_send),
    (c"udp_try_send", luv_udp_try_send),
    (c"udp_try_send2", luv_udp_try_send2),
    (c"udp_recv_start", luv_udp_recv_start),
    (c"udp_recv_stop", luv_udp_recv_stop),
    (c"udp_get_send_queue_size", luv_udp_get_send_queue_size),
    (c"udp_get_send_queue_count", luv_udp_get_send_queue_count),
];

pub(super) const METHODS: &[SafeMethod] = &[
    (c"open", luv_udp_open),
    (c"bind", luv_udp_bind),
    (c"connect", luv_udp_connect),
    (c"getsockname", luv_udp_getsockname),
    (c"getpeername", luv_udp_getpeername),
    (c"set_membership", luv_udp_set_membership),
    (c"set_source_membership", luv_udp_set_source_membership),
    (c"set_multicast_loop", luv_udp_set_multicast_loop),
    (c"set_multicast_ttl", luv_udp_set_multicast_ttl),
    (c"set_multicast_interface", luv_udp_set_multicast_interface),
    (c"set_broadcast", luv_udp_set_broadcast),
    (c"set_ttl", luv_udp_set_ttl),
    (c"send", luv_udp_send),
    (c"try_send", luv_udp_try_send),
    (c"try_send2", luv_udp_try_send2),
    (c"recv_start", luv_udp_recv_start),
    (c"recv_stop", luv_udp_recv_stop),
    (c"get_send_queue_size", luv_udp_get_send_queue_size),
    (c"get_send_queue_count", luv_udp_get_send_queue_count),
];

/// Register `uv_udp` metatable and module functions.
///
extern "C-unwind" fn udp_alloc_cb(udp: Native<'_, Udp>, suggested: usize, buffer: &mut Buffer) {
    let len = if uv::uv_udp_using_recvmmsg(udp) != 0 {
        let count = match HandleData::of(udp).as_ref().map(|data| &data.extra) {
            Some(&HandleExtra::UdpMmsgs(n)) => n,
            _ => 0,
        };
        udp_mmsg_alloc_len(count)
    } else {
        suggested
    };
    stream::allocate_bytes(len, buffer);
}

extern "C-unwind" fn udp_recv_cb(
    udp: Native<'_, Udp>,
    nread: isize,
    buffer: Option<&Buffer>,
    address: Option<Address<'_>>,
    flags: u32,
) {
    let len = usize::try_from(nread).unwrap_or(0);
    // A recvmmsg chunk points inside a shared buffer, which a last call without data frees.
    let owned = flags & UDP_MMSG_FREE != 0 || udp_recv_should_free_buf(flags);
    // SAFETY: the buffer is that of `udp_alloc_cb`, or a chunk of it that is not freed here.
    let bytes = buffer.map(|buffer| unsafe { stream::ReadBytes::new(buffer, len) });
    let bytes = bytes.map(|bytes| {
        if owned {
            Ok(bytes)
        } else {
            Err(ManuallyDrop::new(bytes))
        }
    });
    if flags & UDP_MMSG_FREE != 0 {
        return;
    }
    let Some(data) = HandleData::of(udp) else {
        return;
    };
    let s = data.stack();
    s.push_status(if nread < 0 { nread as i32 } else { 0 });
    if nread < 0 || (nread == 0 && address.is_none()) {
        s.push_nil();
    } else {
        s.push_bytes(match &bytes {
            Some(Ok(bytes)) => bytes.as_slice(),
            Some(Err(bytes)) => bytes.as_slice(),
            None => &[],
        });
    }
    drop(bytes);
    match address {
        Some(address) => _ = push_sockaddr(s, &address.to_storage()),
        None => s.push_nil(),
    }

    s.create_table(0, 2);
    for (mask, name) in [(UDP_PARTIAL, c"partial"), (UDP_MMSG_CHUNK, c"mmsg_chunk")] {
        if flags & mask != 0 {
            s.set_bool_field(name, true);
        }
    }
    data.call_callback(CallbackSlot::Event, 4);
}

fn parse_udp_init_options(s: LuvStack) -> (u32, i32) {
    s.set_top(1);
    let mut mmsgs = 1;
    let family = match s.type_at(1) {
        0 => 0,
        3 | 4 if s.is_number(1) => s.to_integer(1) as u32,
        4 => super::dns::af_string_to_num(s.c_bytes_at(1)) as u32,
        5 => {
            s.get_field(1, c"family");
            let family = if s.is_number(-1) {
                s.to_integer(-1) as u32 & 0xff
            } else if s.type_at(-1) == 4 {
                super::dns::af_string_to_num(s.c_bytes_at(-1)) as u32
            } else if s.type_at(-1) == 0 {
                0
            } else {
                s.arg_error(1, c"family must be string or integer if set");
            };
            s.set_top(-2);
            s.get_field(1, c"mmsgs");
            if s.is_number(-1) {
                mmsgs = s.to_number(-1) as i32;
            } else if s.type_at(-1) != 0 {
                s.arg_error(1, c"mmsgs must be integer if set");
            }
            s.set_top(-2);
            family
        }
        _ => s.arg_error(1, c"expected table, string, or integer"),
    };
    (udp_init_flags(family, mmsgs), mmsgs)
}

fn luv_new_udp(s: LuvStack) -> i32 {
    let (flags, mmsgs) = parse_udp_init_options(s);
    let extra = HandleExtra::UdpMmsgs(mmsgs as usize);
    let udp = handle::create(s, extra, |loop_, udp| uv::uv_udp_init_ex(loop_, udp, flags));
    handle::created(s, udp)
}

fn parse_udp_open_flags(s: LuvStack, idx: i32) -> u32 {
    let mut flags = 0;
    match s.type_at(idx) {
        t if t <= 0 => {}
        _ if s.is_integer(idx) => flags = s.to_integer(idx) as u32,
        5 => {
            for (name, flag) in [(c"reuseaddr", 4), (c"reuseport", 64)] {
                s.get_field(idx, name);
                if s.to_bool(-1) {
                    flags |= flag;
                }
                s.set_top(-2);
            }
        }
        _ => s.arg_error(idx, c"expected integer or table"),
    }
    flags
}

fn luv_udp_open(s: LuvStack) -> i32 {
    let args = |s: LuvStack| (s.check_integer(2) as i32, parse_udp_open_flags(s, 3));
    handle::run_open_with(s, args, |udp, (socket, flags)| {
        uv::uv_udp_open_ex(udp, socket, flags)
    })
}

fn parse_udp_bind_flags(s: LuvStack, idx: i32) -> u32 {
    let mut flags = 0u32;
    if s.get_top() >= idx && s.type_at(idx) == 5 {
        for (name, flag) in [
            (c"reuseaddr", 4),
            (c"ipv6only", 1),
            (c"linux_recverr", 32),
            (c"reuseport", 64),
        ] {
            s.get_field(idx, name);
            if s.to_bool(-1) {
                flags |= flag;
            }
            s.set_top(-2);
        }
    }
    flags
}

fn luv_udp_bind(s: LuvStack) -> i32 {
    bind_sockaddr::<uv::Udp>(s, parse_udp_bind_flags, |udp, address, flags| {
        udp.if_open(|udp| uv::uv_udp_bind(udp, address, flags))
    })
}

fn luv_udp_connect(s: LuvStack) -> i32 {
    let top = s.get_top();
    let udp = handle::check(s, 1);
    let address = destination(s, 2, 3, top);
    let connect = |udp| uv::udp_connect(udp, address.as_ref());
    s.push_result(udp.native().if_open(connect))
}

fn luv_udp_getsockname(s: LuvStack) -> i32 {
    query_sockname(s, uv::uv_udp_getsockname)
}

fn luv_udp_getpeername(s: LuvStack) -> i32 {
    query_sockname(s, uv::uv_udp_getpeername)
}

fn membership(s: LuvStack, index: i32) -> i32 {
    s.check_option(index, &[c"leave", c"join"])
}

fn interface_address<'a>(s: &'a LuvStack<'_>) -> Option<Text<'a>> {
    if s.is_string(3) {
        return Some(s.check_cstr(3).into());
    }
    if s.type_at(3) != 0 {
        s.arg_error(3, c"expected string or nil");
    }
    None
}

fn luv_udp_set_membership(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    let multicast = s.check_cstr(2).into();
    let interface = interface_address(&s);
    let membership = membership(s, 4);
    let set = |udp| uv::uv_udp_set_membership(udp, multicast, interface, membership);
    s.push_result(udp.native().if_open(set))
}

fn luv_udp_set_source_membership(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    let multicast = s.check_cstr(2).into();
    let interface = interface_address(&s);
    let source = s.check_cstr(4).into();
    let membership = membership(s, 5);
    s.push_result(udp.native().if_open(|udp| {
        uv::uv_udp_set_source_membership(udp, multicast, interface, source, membership)
    }))
}

fn luv_udp_set_multicast_loop(s: LuvStack) -> i32 {
    let on = |s: LuvStack| i32::from(s.check_bool(2));
    handle::run_arg(s, on, uv::uv_udp_set_multicast_loop)
}

fn luv_udp_set_multicast_ttl(s: LuvStack) -> i32 {
    let ttl = |s: LuvStack| s.check_integer(2) as i32;
    handle::run_arg(s, ttl, uv::uv_udp_set_multicast_ttl)
}

fn luv_udp_set_multicast_interface(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    let interface = s.check_cstr(2).into();
    s.push_result(uv::uv_udp_set_multicast_interface(udp.native(), interface))
}

fn luv_udp_set_broadcast(s: LuvStack) -> i32 {
    let on = |s: LuvStack| i32::from(s.check_bool(2));
    handle::run_arg(s, on, uv::uv_udp_set_broadcast)
}

fn luv_udp_set_ttl(s: LuvStack) -> i32 {
    let ttl = |s: LuvStack| s.check_number(2) as i32;
    handle::run_arg(s, ttl, uv::uv_udp_set_ttl)
}

fn destination(
    s: LuvStack,
    host_index: i32,
    port_index: i32,
    input_top: i32,
) -> Option<libc::sockaddr_storage> {
    let argument_type = |index| {
        if index > input_top {
            -1
        } else {
            s.type_at(index)
        }
    };
    let host_type = argument_type(host_index);
    let port_type = argument_type(port_index);
    if host_type == 0 && port_type == 0 {
        return None;
    }
    if host_type == 4 && port_type == 3 {
        let port = s.to_integer(port_index) as i32;
        return Some(check_address(s, host_index, port));
    }
    if host_type == 0 || port_type == 0 {
        s.arg_error(
            if host_type == 0 {
                port_index
            } else {
                host_index
            },
            c"Both host and port must be nil if one is nil",
        );
    }
    if host_type != 4 {
        s.arg_error(host_index, c"Host must be string or nil");
    } else {
        s.arg_error(port_index, c"Port must be number or nil");
    }
}

/// What libuv does with a datagram on a socket after close(), when that is not to send it.
enum Unsent {
    Refused(i32),
    /// The request ends with this status when the socket is closed.
    Ends(i32),
}

fn unsent_after_close(udp: &handle::Live<uv::Udp>, addressed: bool) -> Option<Unsent> {
    if udp.native().open().is_some() {
        return None;
    }
    if uv::closing_udp_is_connected(udp.native()) {
        // It has a peer, but no descriptor any more.
        return Some(match addressed {
            true => Unsent::Refused(-libc::EISCONN),
            false => Unsent::Ends(-libc::EBADF),
        });
    }
    // The first one is sent at once, and the others would be when the loop runs.
    let waits = |udp| uv::uv_udp_get_send_queue_count(udp) != 0;
    let waiting = waits(udp.native()) || waits(udp.target()) || udp.unsent().0 != 0;
    (addressed && waiting).then_some(Unsent::Ends(-libc::ECANCELED))
}

fn luv_udp_send(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    let address = destination(s, 3, 4, s.get_top());
    let callback = s.type_at(5) > 0;
    if callback {
        s.check_callable(5);
    }
    let buffers = stream::buffers(s, 2, true);
    let reference = if callback {
        req::continuation(s, 5)
    } else {
        super::NOREF
    };
    let r = req::alloc(s, ReqKind::UdpSend, reference);
    buffers.retain(s, &r);
    let (first, count) = (buffers.as_ptr(), buffers.count());
    let send = || {
        r.request.submit(|r| {
            // SAFETY: the request roots the strings until `complete`. libuv copies the descriptors
            // and the address.
            udp.submit(r, |r, udp| unsafe {
                uv::uv_udp_send(r, udp, first, count, address.as_ref(), stream::complete)
            })
        })
    };
    let status = match unsent_after_close(&udp, address.is_some()) {
        None => send(),
        Some(Unsent::Refused(status)) => status,
        Some(Unsent::Ends(status)) => udp.end_unsent(&r, status, buffers.size()),
    };
    if status < 0 {
        return req::finish_submit(s, &r, status);
    }
    s.push_integer(status as isize);
    1
}

fn luv_udp_try_send(s: LuvStack) -> i32 {
    let top = s.get_top();
    let udp = handle::check(s, 1);
    let buffers = stream::buffers(s, 2, false);
    let address = destination(s, 3, 4, top);
    // SAFETY: the strings that `buffers` describes are on the stack for this call.
    let send = |udp: uv::Open<'_, _>| unsafe {
        uv::uv_udp_try_send(udp, buffers.as_ptr(), buffers.count(), address.as_ref())
    };
    let status = match unsent_after_close(&udp, address.is_some()) {
        None => udp.for_request().map_or(-libc::ECANCELED, send),
        Some(Unsent::Refused(status)) => status,
        Some(Unsent::Ends(status)) if status == -libc::ECANCELED => -libc::EAGAIN,
        Some(Unsent::Ends(status)) => status,
    };
    s.push_result(status)
}

fn batch_message(
    s: LuvStack,
    row: i32,
    roots: i32,
) -> (stream::Buffers, Option<libc::sockaddr_storage>) {
    s.raw_geti(2, row);
    let element = s.get_top();
    s.get_field(element, c"data");
    let datum = element + 1;
    let buffers = stream::buffers(s, -1, false);
    let top = s.get_top();
    s.create_table(top - datum + 1, 0);
    for index in datum..=top {
        s.push_value(index);
        s.raw_seti(-2, index - datum + 1);
    }
    s.raw_seti(roots, row);
    s.set_top(element);

    s.get_field(element, c"addr");
    let out = if s.type_at(-1) == 0 {
        None
    } else {
        let addr = s.get_top();
        s.get_field(addr, c"ip");
        s.get_field(addr, c"port");
        destination(s, -2, -1, addr + 2)
    };
    s.set_top(element - 1);
    (buffers, out)
}

fn parse_try_send2_flags(s: LuvStack, idx: i32) -> u32 {
    match s.type_at(idx) {
        -1 | 0 | 5 => 0,
        3 => s.to_integer(idx) as u32,
        _ => s.arg_error(idx, c"expected nil, integer, or table"),
    }
}

fn luv_udp_try_send2(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    s.check_type(2, 5);
    let count = s.obj_len(2);
    if count > i32::MAX as usize {
        s.raise_error("Failed to allocate addrs");
    }
    let flags = parse_try_send2_flags(s, 3);
    s.create_table(count as i32, 0);
    let roots = s.get_top();
    let messages: Vec<_> = (0..count)
        .map(|slot| batch_message(s, (slot + 1) as i32, roots))
        .collect();
    let mut buffers: Vec<_> = messages.iter().map(|(data, _)| data.as_ptr()).collect();
    let mut counts: Vec<_> = messages.iter().map(|(data, _)| data.count()).collect();
    let mut addresses: Vec<_> = messages
        .iter()
        .map(|(_, address)| address.as_ref())
        .collect();
    // SAFETY: each array has `count` items; `messages` and the table at `roots` keep what they
    // point to for this call.
    let status = unsafe {
        uv::uv_udp_try_send2(
            udp.target(),
            count as u32,
            buffers.as_mut_ptr(),
            counts.as_mut_ptr(),
            addresses.as_mut_ptr(),
            flags,
        )
    };
    s.push_result(status)
}

fn luv_udp_recv_start(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    handle::set_callback(s, &udp, CallbackSlot::Event, 2);
    let start = |udp| uv::uv_udp_recv_start(udp, udp_alloc_cb, udp_recv_cb);
    s.push_result(udp.native().if_open(start))
}

fn luv_udp_recv_stop(s: LuvStack) -> i32 {
    handle::run(s, uv::uv_udp_recv_stop)
}

fn luv_udp_get_send_queue_size(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    let size = uv::uv_udp_get_send_queue_size(udp.target()) + udp.unsent().1;
    s.push_integer(size as isize);
    1
}

fn luv_udp_get_send_queue_count(s: LuvStack) -> i32 {
    let udp = handle::check(s, 1);
    let count = uv::uv_udp_get_send_queue_count(udp.target()) + udp.unsent().0;
    s.push_integer(count as isize);
    1
}

#[cfg(test)]
mod udp_safe_tests {
    use super::{
        UDP_MMSG_CHUNK, UDP_PARTIAL, UDP_RECVMMSG, libc, size_of, sockaddr_copy_len,
        udp_init_flags, udp_mmsg_alloc_len, udp_recv_should_free_buf,
    };

    #[test]
    fn sockaddr_copy_len_and_recv_free_flag_match_contract() {
        assert_eq!(
            sockaddr_copy_len(libc::AF_INET6),
            size_of::<libc::sockaddr_in6>()
        );
        assert_eq!(
            sockaddr_copy_len(libc::AF_INET),
            size_of::<libc::sockaddr_in>()
        );
        assert!(udp_recv_should_free_buf(0));
        assert!(udp_recv_should_free_buf(UDP_PARTIAL));
        assert!(!udp_recv_should_free_buf(UDP_MMSG_CHUNK));
        assert!(!udp_recv_should_free_buf(UDP_PARTIAL | UDP_MMSG_CHUNK));
    }

    #[test]
    fn udp_init_flags_and_mmsg_alloc_len_match_contract() {
        assert_eq!(udp_init_flags(2, 1), 2);
        assert_eq!(udp_init_flags(2, 4), 2 | UDP_RECVMMSG);
        assert_eq!(udp_mmsg_alloc_len(2), 128 * 1024);
        assert_eq!(udp_mmsg_alloc_len(usize::MAX), usize::MAX);
    }
}
