//! Steel bindings for `vim.uv` UDP (20) and TTY (6) APIs — 26 functions total.
//!
//! Registered directly as `"uv/<name>"` in `rvim/uv` via `register_uv_fn!`.

use super::{
    Result, RootedCallback, absent, bytes, field, integer, invalid, lua_bytes, luv_result, record,
    string,
};
use crate::ffi::libuv as ffi;
use crate::runtime_rs::uv::{
    backend::libuv::raw_main_loop,
    error::{UvError, UvResult},
};
use ::steel::{
    SteelVal,
    rvals::{Custom, FromSteelVal, IntoSteelVal},
    steel_vm::builtin::{Arity, BuiltInModule},
};
use core::ffi::{CStr, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use std::cell::RefCell;
use std::ffi::CString;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::rc::Rc;

macro_rules! register_uv_fn {
    ($module:expr, $name:literal, $min:expr, $max:expr, |$args:ident| $body:block) => {
        $module.register_native_fn(
            $name,
            move |$args: &[SteelVal]| -> Result<SteelVal> {
                #[allow(unused_comparisons)]
                if $args.len() < $min || $args.len() > $max {
                    return Err(invalid(format!("{}: incorrect argument count", $name)));
                }
                $body
            },
            Arity::Range($min, $max),
        );
    };
}

// ---------------------------------------------------------------------------
// Portable sockaddr / uv_buf_t layouts
// ---------------------------------------------------------------------------

#[repr(C)]
struct UvBuf {
    base: *mut u8,
    len: usize,
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct SockAddrIn {
    sin_len: u8,
    sin_family: u8,
    sin_port: u16,
    sin_addr: [u8; 4],
    sin_zero: [u8; 8],
}

#[cfg(not(target_os = "macos"))]
#[repr(C)]
#[derive(Clone, Copy)]
struct SockAddrIn {
    sin_family: u16,
    sin_port: u16,
    sin_addr: [u8; 4],
    sin_zero: [u8; 8],
}

#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct SockAddrIn6 {
    sin6_len: u8,
    sin6_family: u8,
    sin6_port: u16,
    sin6_flowinfo: u32,
    sin6_addr: [u8; 16],
    sin6_scope_id: u32,
}

#[cfg(not(target_os = "macos"))]
#[repr(C)]
#[derive(Clone, Copy)]
struct SockAddrIn6 {
    sin6_family: u16,
    sin6_port: u16,
    sin6_flowinfo: u32,
    sin6_addr: [u8; 16],
    sin6_scope_id: u32,
}

#[repr(C, align(8))]
#[derive(Clone, Copy)]
union RawSockAddr {
    v4: SockAddrIn,
    v6: SockAddrIn6,
    raw: [u8; 128],
}

fn encode_sockaddr(addr: SocketAddr) -> RawSockAddr {
    match addr {
        SocketAddr::V4(v4) => RawSockAddr {
            v4: SockAddrIn {
                #[cfg(target_os = "macos")]
                sin_len: core::mem::size_of::<SockAddrIn>() as u8,
                sin_family: 2,
                sin_port: v4.port().to_be(),
                sin_addr: v4.ip().octets(),
                sin_zero: [0; 8],
            },
        },
        SocketAddr::V6(v6) => RawSockAddr {
            v6: SockAddrIn6 {
                #[cfg(target_os = "macos")]
                sin6_len: core::mem::size_of::<SockAddrIn6>() as u8,
                #[cfg(target_os = "macos")]
                sin6_family: 30,
                #[cfg(not(target_os = "macos"))]
                sin6_family: 10,
                sin6_port: v6.port().to_be(),
                sin6_flowinfo: v6.flowinfo(),
                sin6_addr: v6.ip().octets(),
                sin6_scope_id: v6.scope_id(),
            },
        },
    }
}

unsafe fn decode_raw_sockaddr(ptr: *const c_void) -> Option<SocketAddr> {
    if ptr.is_null() {
        return None;
    }
    #[cfg(target_os = "macos")]
    // SAFETY: Caller passes a valid `sockaddr` pointer; on macOS byte 1 is `sa_family`.
    let family = unsafe { *(ptr.cast::<u8>().add(1)) as i32 };
    #[cfg(not(target_os = "macos"))]
    // SAFETY: Caller passes a valid `sockaddr` pointer; on Linux/Windows first u16 is `sa_family`.
    let family = unsafe { *(ptr.cast::<u16>()) as i32 };

    if family == 2 {
        // SAFETY: `family == AF_INET` confirms `SockAddrIn` layout.
        let sa = unsafe { *(ptr.cast::<SockAddrIn>()) };
        Some(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::from(sa.sin_addr)),
            u16::from_be(sa.sin_port),
        ))
    } else if family == 10 || family == 30 {
        // SAFETY: `family == AF_INET6` confirms `SockAddrIn6` layout.
        let sa = unsafe { *(ptr.cast::<SockAddrIn6>()) };
        Some(SocketAddr::new(
            IpAddr::V6(Ipv6Addr::from(sa.sin6_addr)),
            u16::from_be(sa.sin6_port),
        ))
    } else {
        None
    }
}

fn addr_record(sa: SocketAddr) -> Result<SteelVal> {
    record([
        ("ip", sa.ip().to_string().into()),
        ("port", i64::from(sa.port()).into_steelval()?),
        (
            "family",
            if sa.is_ipv4() { "inet" } else { "inet6" }
                .to_owned()
                .into(),
        ),
    ])
}

fn parse_sockaddr_args(ip_val: &SteelVal, port_val: &SteelVal) -> Result<SocketAddr> {
    let ip_s = String::from_steelval(ip_val)?;
    let ip: IpAddr = ip_s
        .parse()
        .map_err(|_| invalid(format!("invalid IP address: '{ip_s}'")))?;
    let port: u16 = integer(port_val)?;
    Ok(SocketAddr::new(ip, port))
}

fn parse_family_flag(val: Option<&SteelVal>) -> Result<u32> {
    let Some(v) = val.filter(|v| !absent(v)) else {
        return Ok(0);
    };
    if let SteelVal::IntV(n) = v {
        return Ok(*n as u32);
    }
    let s = if let SteelVal::HashMapV(_) = v {
        field(v, "family")?
            .filter(|x| !absent(x))
            .map(String::from_steelval)
            .transpose()?
            .unwrap_or_default()
    } else {
        String::from_steelval(v)?
    };
    match s.as_str() {
        "" | "unspec" => Ok(0),
        "inet" => Ok(2),
        #[cfg(target_os = "macos")]
        "inet6" => Ok(30),
        #[cfg(not(target_os = "macos"))]
        "inet6" => Ok(10),
        _ => Err(invalid(format!("invalid address family: '{s}'"))),
    }
}

fn parse_membership(val: &SteelVal) -> Result<i32> {
    if let SteelVal::IntV(n) = val {
        return Ok(*n as i32);
    }
    let s = String::from_steelval(val)?;
    match s.as_str() {
        "leave" => Ok(0),
        "join" => Ok(1),
        _ => Err(invalid(format!("invalid membership: '{s}'"))),
    }
}

// ---------------------------------------------------------------------------
// UDP handle wrapper (`uv_udp_t` on editor main loop)
// ---------------------------------------------------------------------------

#[repr(C, align(16))]
struct UdpStorage([MaybeUninit<u8>; 512]);

struct UdpInner {
    raw: Box<UdpStorage>,
    recv_cb: Option<Box<RootedCallback>>,
    closing: bool,
    _walk: super::WalkToken,
}

unsafe extern "C" fn udp_close_cb(handle: *mut c_void) {
    // SAFETY: `handle` was created via `Box::into_raw(Box<UdpStorage>)`.
    drop(unsafe { Box::from_raw(handle.cast::<UdpStorage>()) });
}

unsafe extern "C" fn udp_alloc_cb(_handle: *mut c_void, suggested: usize, buf: *mut c_void) {
    let len = suggested.clamp(1, 65536);
    let block = Box::<[u8]>::new_uninit_slice(len);
    let base = Box::into_raw(block).cast::<u8>();
    // SAFETY: libuv provides writable `uv_buf_t` storage; `udp_recv_cb` reclaims `base`.
    unsafe { buf.cast::<UvBuf>().write(UvBuf { base, len }) };
}

unsafe extern "C" fn udp_recv_cb(
    handle: *mut c_void,
    nread: isize,
    buf: *const c_void,
    addr: *const c_void,
    flags: u32,
) {
    let owned = if !buf.is_null() {
        // SAFETY: `buf` points to the `UvBuf` filled by `udp_alloc_cb`.
        let b = unsafe { &*buf.cast::<UvBuf>() };
        if !b.base.is_null() {
            let slice_ptr = ptr::slice_from_raw_parts_mut(b.base.cast::<MaybeUninit<u8>>(), b.len);
            // SAFETY: `udp_alloc_cb` allocated this exact slice via `Box::<[u8]>::new_uninit_slice`.
            Some(unsafe { Box::from_raw(slice_ptr) })
        } else {
            None
        }
    } else {
        None
    };

    // SAFETY: `uv_handle_get_data` returns `*const RootedCallback` installed by `udp_recv_start`.
    let data = unsafe { ffi::uv_handle_get_data(handle) };
    if data.is_null() {
        return;
    }
    // SAFETY: `data` points to live `UdpInner::recv_cb`.
    let cb = unsafe { &*(data.cast::<RootedCallback>()) };
    if nread < 0 {
        // SAFETY: libuv returns static NUL-terminated error name.
        let name = unsafe { CStr::from_ptr(ffi::uv_err_name(nread as i32).cast()) };
        cb.fast(&[string(name)]);
        return;
    }
    if nread == 0 && addr.is_null() {
        return;
    }
    let payload = if let Some(box_slice) = owned {
        let len = (nread as usize).min(box_slice.len());
        // SAFETY: libuv initialized the first `len` bytes of the buffer.
        let slice = unsafe { core::slice::from_raw_parts(box_slice.as_ptr().cast::<u8>(), len) };
        lua_bytes(slice.to_vec())
    } else {
        SteelVal::Void
    };
    // SAFETY: `addr` is either null or a valid `sockaddr` for the duration of `udp_recv_cb`.
    let addr_val = unsafe { decode_raw_sockaddr(addr) }
        .and_then(|sa| addr_record(sa).ok())
        .unwrap_or(SteelVal::Void);
    let flags_val = record([
        ("partial", SteelVal::BoolV((flags & 2) != 0)),
        ("mmsg_chunk", SteelVal::BoolV((flags & 8) != 0)),
    ])
    .unwrap_or(SteelVal::Void);
    cb.fast(&[SteelVal::Void, payload, addr_val, flags_val]);
}

#[repr(C, align(16))]
struct UdpSendReq {
    storage: [MaybeUninit<u8>; 512],
    _payload: Vec<u8>,
    cb: Option<RootedCallback>,
}

unsafe extern "C" fn udp_send_done(req: *mut c_void, status: i32) {
    // SAFETY: `req` was allocated by `Box::into_raw(Box<UdpSendReq>)` in `uv/udp-send`.
    let boxed = unsafe { Box::from_raw(req.cast::<UdpSendReq>()) };
    if let Some(cb) = boxed.cb {
        if status < 0 {
            // SAFETY: libuv returns static NUL-terminated error name.
            let name = unsafe { CStr::from_ptr(ffi::uv_err_name(status).cast()) };
            cb.fast(&[string(name)]);
        } else {
            cb.fast(&[SteelVal::Void]);
        }
    }
}

struct UdpOwner(RefCell<Option<UdpInner>>);

impl Drop for UdpOwner {
    fn drop(&mut self) {
        if let Some(mut inner) = self.0.borrow_mut().take()
            && !inner.closing
        {
            inner.closing = true;
            let raw_ptr = Box::into_raw(inner.raw).cast::<c_void>();
            // SAFETY: `raw_ptr` is an initialized `uv_udp_t` on the main loop.
            unsafe {
                ffi::uv_handle_set_data(raw_ptr, ptr::null_mut());
                let _ = ffi::uv_udp_recv_stop(raw_ptr);
                ffi::uv_close(raw_ptr, Some(udp_close_cb));
            }
        }
    }
}

#[derive(Clone)]
struct UdpHandle(Rc<UdpOwner>);

impl Custom for UdpHandle {}

fn with_udp_raw<T>(
    val: &SteelVal,
    f: impl FnOnce(*mut c_void, &mut UdpInner) -> Result<T>,
) -> Result<T> {
    let handle = UdpHandle::from_steelval(val)?;
    let mut guard = handle.0.0.borrow_mut();
    let inner = guard
        .as_mut()
        .ok_or_else(|| invalid("udp handle is closed"))?;
    let raw_ptr = inner.raw.as_mut() as *mut UdpStorage as *mut c_void;
    f(raw_ptr, inner)
}

fn new_udp_impl(flags: u32) -> UvResult<UdpHandle> {
    crate::runtime_rs::uv::ensure_main_loop()?;
    let mut storage = Box::new(UdpStorage([MaybeUninit::uninit(); 512]));
    let raw_ptr = storage.as_mut() as *mut UdpStorage as *mut c_void;
    // SAFETY: `ensure_main_loop` verified the main loop; `storage` exceeds `sizeof(uv_udp_t)`.
    let status = unsafe {
        let loop_ = raw_main_loop();
        if flags != 0 {
            ffi::uv_udp_init_ex(loop_, raw_ptr, flags)
        } else {
            ffi::uv_udp_init(loop_, raw_ptr)
        }
    };
    UvError::from_status(status)?;
    // SAFETY: `raw_ptr` is an initialized `uv_udp_t`.
    unsafe { ffi::uv_handle_set_data(raw_ptr, ptr::null_mut()) };
    Ok(UdpHandle(Rc::new(UdpOwner(RefCell::new(Some(UdpInner {
        raw: storage,
        recv_cb: None,
        closing: false,
        _walk: super::register_walk_handle("udp"),
    }))))))
}

// ---------------------------------------------------------------------------
// TTY handle wrapper (`uv_tty_t` on editor main loop)
// ---------------------------------------------------------------------------

#[repr(C, align(16))]
struct TtyStorage([MaybeUninit<u8>; 512]);

struct TtyOwner(RefCell<Option<(Box<TtyStorage>, super::WalkToken)>>);

unsafe extern "C" fn tty_close_cb(handle: *mut c_void) {
    // SAFETY: `handle` was allocated by `Box::into_raw(Box<TtyStorage>)`.
    drop(unsafe { Box::from_raw(handle.cast::<TtyStorage>()) });
}

impl Drop for TtyOwner {
    fn drop(&mut self) {
        if let Some((raw, _walk)) = self.0.borrow_mut().take() {
            let raw_ptr = Box::into_raw(raw).cast::<c_void>();
            // SAFETY: `raw_ptr` is an initialized `uv_tty_t` on the main loop.
            unsafe { ffi::uv_close(raw_ptr, Some(tty_close_cb)) };
        }
    }
}

#[derive(Clone)]
struct TtyHandle(Rc<TtyOwner>);

impl Custom for TtyHandle {}

fn parse_tty_mode(val: &SteelVal) -> Result<i32> {
    if let SteelVal::IntV(n) = val {
        return Ok(*n as i32);
    }
    let s = String::from_steelval(val)?;
    match s.as_str() {
        "normal" => Ok(0),
        "raw" => Ok(1),
        "io" => Ok(2),
        "raw_vt" => Ok(3),
        _ => Err(invalid(format!("invalid tty mode: '{s}'"))),
    }
}

fn parse_vterm_state(val: &SteelVal) -> Result<i32> {
    if let SteelVal::IntV(n) = val {
        return Ok(*n as i32);
    }
    let s = String::from_steelval(val)?;
    match s.as_str() {
        "supported" => Ok(0),
        "unsupported" => Ok(1),
        _ => Err(invalid(format!("invalid vterm state: '{s}'"))),
    }
}

// ---------------------------------------------------------------------------
// Module registration (26 APIs: 20 UDP + 6 TTY)
// ---------------------------------------------------------------------------

pub(super) fn register(module: &mut BuiltInModule) {
    // UDP (20)
    register_uv_fn!(module, "uv/new-udp", 0, 1, |args| {
        let flags = parse_family_flag(args.first())?;
        luv_result(new_udp_impl(flags), &[], IntoSteelVal::into_steelval)
    });
    register_uv_fn!(module, "uv/udp-open", 2, 3, |args| {
        let sock: i32 = integer(&args[1])?;
        let flags: u32 = args
            .get(2)
            .filter(|v| !absent(v))
            .map(integer::<u32>)
            .transpose()?
            .unwrap_or(0);
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`.
            let rc = unsafe { ffi::uv_udp_open_ex(raw, sock, flags) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-bind", 3, 4, |args| {
        let sa = parse_sockaddr_args(&args[1], &args[2])?;
        let flags: u32 = match args.get(3).filter(|v| !absent(v)) {
            None => 0,
            Some(SteelVal::IntV(n)) => *n as u32,
            Some(v) => {
                let mut f = 0u32;
                if field(v, "ipv6only")?
                    .and_then(|x| bool::from_steelval(x).ok())
                    .unwrap_or(false)
                {
                    f |= 1;
                }
                if field(v, "reuseaddr")?
                    .and_then(|x| bool::from_steelval(x).ok())
                    .unwrap_or(false)
                {
                    f |= 4;
                }
                if field(v, "reuseport")?
                    .and_then(|x| bool::from_steelval(x).ok())
                    .unwrap_or(false)
                {
                    f |= 64;
                }
                f
            }
        };
        let encoded = encode_sockaddr(sa);
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t` and `encoded` is a valid `sockaddr`.
            let rc = unsafe { ffi::uv_udp_bind(raw, (&raw const encoded).cast(), flags) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-connect", 1, 3, |args| {
        let encoded = if args.len() >= 3 && !absent(&args[1]) {
            Some(encode_sockaddr(parse_sockaddr_args(&args[1], &args[2])?))
        } else {
            None
        };
        with_udp_raw(&args[0], |raw, _| {
            let ptr = encoded
                .as_ref()
                .map_or(ptr::null(), |e| (e as *const RawSockAddr).cast());
            // SAFETY: `raw` is a live `uv_udp_t` and `ptr` is null (disconnect) or a valid `sockaddr`.
            let rc = unsafe { ffi::uv_udp_connect(raw, ptr) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-getsockname", 1, 1, |args| {
        with_udp_raw(&args[0], |raw, _| {
            let mut storage = RawSockAddr { raw: [0; 128] };
            let mut len = core::mem::size_of::<RawSockAddr>() as i32;
            // SAFETY: `raw` is a live `uv_udp_t` and `storage` holds `len` writable bytes.
            let rc = unsafe { ffi::uv_udp_getsockname(raw, (&raw mut storage).cast(), &mut len) };
            luv_result(UvError::from_status(rc), &[], |_| {
                // SAFETY: `uv_udp_getsockname` initialized `storage` on success.
                let sa = unsafe { decode_raw_sockaddr((&raw const storage).cast()) }
                    .ok_or_else(|| invalid("uv/udp-getsockname: unsupported address family"))?;
                addr_record(sa)
            })
        })
    });
    register_uv_fn!(module, "uv/udp-getpeername", 1, 1, |args| {
        with_udp_raw(&args[0], |raw, _| {
            let mut storage = RawSockAddr { raw: [0; 128] };
            let mut len = core::mem::size_of::<RawSockAddr>() as i32;
            // SAFETY: `raw` is a live `uv_udp_t` and `storage` holds `len` writable bytes.
            let rc = unsafe { ffi::uv_udp_getpeername(raw, (&raw mut storage).cast(), &mut len) };
            luv_result(UvError::from_status(rc), &[], |_| {
                // SAFETY: `uv_udp_getpeername` initialized `storage` on success.
                let sa = unsafe { decode_raw_sockaddr((&raw const storage).cast()) }
                    .ok_or_else(|| invalid("uv/udp-getpeername: unsupported address family"))?;
                addr_record(sa)
            })
        })
    });
    register_uv_fn!(module, "uv/udp-get-send-queue-size", 1, 1, |args| {
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`.
            let sz = unsafe { ffi::uv_udp_get_send_queue_size(raw) };
            (sz as i64).into_steelval()
        })
    });
    register_uv_fn!(module, "uv/udp-get-send-queue-count", 1, 1, |args| {
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`.
            let cnt = unsafe { ffi::uv_udp_get_send_queue_count(raw) };
            (cnt as i64).into_steelval()
        })
    });
    register_uv_fn!(module, "uv/udp-set-broadcast", 2, 2, |args| {
        let on = bool::from_steelval(&args[1])?;
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`.
            let rc = unsafe { ffi::uv_udp_set_broadcast(raw, i32::from(on)) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-set-ttl", 2, 2, |args| {
        let ttl: i32 = integer(&args[1])?;
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`.
            let rc = unsafe { ffi::uv_udp_set_ttl(raw, ttl) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-set-multicast-loop", 2, 2, |args| {
        let on = bool::from_steelval(&args[1])?;
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`.
            let rc = unsafe { ffi::uv_udp_set_multicast_loop(raw, i32::from(on)) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-set-multicast-ttl", 2, 2, |args| {
        let ttl: i32 = integer(&args[1])?;
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`.
            let rc = unsafe { ffi::uv_udp_set_multicast_ttl(raw, ttl) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-set-multicast-interface", 2, 2, |args| {
        let iface = CString::new(String::from_steelval(&args[1])?)
            .map_err(|_| invalid("invalid interface address"))?;
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t` and `iface` is NUL-terminated.
            let rc = unsafe { ffi::uv_udp_set_multicast_interface(raw, iface.as_ptr()) };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-set-membership", 4, 4, |args| {
        let mc = CString::new(String::from_steelval(&args[1])?)
            .map_err(|_| invalid("invalid multicast address"))?;
        let iface = (!absent(&args[2]))
            .then(|| {
                CString::new(String::from_steelval(&args[2])?)
                    .map_err(|_| invalid("invalid interface address"))
            })
            .transpose()?;
        let mem = parse_membership(&args[3])?;
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t` and strings are NUL-terminated or null.
            let rc = unsafe {
                ffi::uv_udp_set_membership(
                    raw,
                    mc.as_ptr(),
                    iface.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
                    mem,
                )
            };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-set-source-membership", 5, 5, |args| {
        let mc = CString::new(String::from_steelval(&args[1])?)
            .map_err(|_| invalid("invalid multicast address"))?;
        let iface = (!absent(&args[2]))
            .then(|| {
                CString::new(String::from_steelval(&args[2])?)
                    .map_err(|_| invalid("invalid interface address"))
            })
            .transpose()?;
        let src = CString::new(String::from_steelval(&args[3])?)
            .map_err(|_| invalid("invalid source address"))?;
        let mem = parse_membership(&args[4])?;
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t` and strings are NUL-terminated or null.
            let rc = unsafe {
                ffi::uv_udp_set_source_membership(
                    raw,
                    mc.as_ptr(),
                    iface.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
                    src.as_ptr(),
                    mem,
                )
            };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-recv-start", 2, 2, |args| {
        let cb = Box::new(RootedCallback::new(&args[1])?);
        with_udp_raw(&args[0], |raw, inner| {
            let cb_ptr = (&*cb as *const RootedCallback) as *mut c_void;
            inner.recv_cb = Some(cb);
            // SAFETY: `raw` is a live `uv_udp_t`; `cb_ptr` stays live in `inner.recv_cb`.
            let rc = unsafe {
                ffi::uv_handle_set_data(raw, cb_ptr);
                ffi::uv_udp_recv_start(raw, udp_alloc_cb, udp_recv_cb)
            };
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-recv-stop", 1, 1, |args| {
        with_udp_raw(&args[0], |raw, inner| {
            // SAFETY: `raw` is a live `uv_udp_t`; clear data before dropping callback.
            let rc = unsafe {
                ffi::uv_handle_set_data(raw, ptr::null_mut());
                ffi::uv_udp_recv_stop(raw)
            };
            inner.recv_cb = None;
            luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
        })
    });
    register_uv_fn!(module, "uv/udp-try-send", 2, 4, |args| {
        let data = bytes(&args[1])?;
        let encoded = if args.len() >= 4 && !absent(&args[2]) {
            Some(encode_sockaddr(parse_sockaddr_args(&args[2], &args[3])?))
        } else {
            None
        };
        let buf = UvBuf {
            base: data.as_ptr() as *mut u8,
            len: data.len(),
        };
        with_udp_raw(&args[0], |raw, _| {
            let addr_ptr = encoded
                .as_ref()
                .map_or(ptr::null(), |e| (e as *const RawSockAddr).cast());
            // SAFETY: `raw` is a live `uv_udp_t`; `buf` and `addr_ptr` are valid for this sync call.
            let rc = unsafe { ffi::uv_udp_try_send(raw, (&raw const buf).cast(), 1, addr_ptr) };
            if rc < 0 {
                luv_result(Err(UvError(rc)), &[], |()| Ok(SteelVal::Void))
            } else {
                Ok(SteelVal::IntV(rc as isize))
            }
        })
    });
    register_uv_fn!(module, "uv/udp-try-send2", 2, 4, |args| {
        // Supports sending a single message or a list of `{data, ip, port}` / `(data ip port)` specs.
        let data = bytes(&args[1])?;
        let encoded = if args.len() >= 4 && !absent(&args[2]) {
            Some(encode_sockaddr(parse_sockaddr_args(&args[2], &args[3])?))
        } else {
            None
        };
        let mut buf = UvBuf {
            base: data.as_ptr() as *mut u8,
            len: data.len(),
        };
        let mut bufs_ptr: [*mut c_void; 1] = [(&raw mut buf).cast()];
        let mut nbufs: [u32; 1] = [1];
        let mut addr_storage = encoded;
        let mut addrs_ptr: [*mut c_void; 1] = [addr_storage
            .as_mut()
            .map_or(ptr::null_mut(), |e| (e as *mut RawSockAddr).cast())];
        with_udp_raw(&args[0], |raw, _| {
            // SAFETY: `raw` is a live `uv_udp_t`; arrays have length 1 matching `count = 1`.
            let rc = unsafe {
                ffi::uv_udp_try_send2(
                    raw,
                    1,
                    bufs_ptr.as_mut_ptr(),
                    nbufs.as_mut_ptr(),
                    addrs_ptr.as_mut_ptr(),
                    0,
                )
            };
            if rc < 0 {
                luv_result(Err(UvError(rc)), &[], |()| Ok(SteelVal::Void))
            } else {
                Ok(SteelVal::IntV(rc as isize))
            }
        })
    });
    register_uv_fn!(module, "uv/udp-send", 2, 5, |args| {
        let data = bytes(&args[1])?;
        let encoded = if args.len() >= 4 && !absent(&args[2]) {
            Some(encode_sockaddr(parse_sockaddr_args(&args[2], &args[3])?))
        } else {
            None
        };
        let cb = args
            .get(4)
            .filter(|v| !absent(v))
            .map(RootedCallback::new)
            .transpose()?;
        let req = Box::new(UdpSendReq {
            storage: [MaybeUninit::uninit(); 512],
            _payload: data,
            cb,
        });
        let buf = UvBuf {
            base: req._payload.as_ptr() as *mut u8,
            len: req._payload.len(),
        };
        with_udp_raw(&args[0], |raw, _| {
            let addr_ptr = encoded
                .as_ref()
                .map_or(ptr::null(), |e| (e as *const RawSockAddr).cast());
            let req_ptr = Box::into_raw(req);
            // SAFETY: `raw` is a live `uv_udp_t`; `req_ptr` owns `_payload` and stays allocated
            // until `udp_send_done` frees it (or we reclaim it immediately on sync error).
            let rc = unsafe {
                ffi::uv_udp_send(
                    req_ptr.cast(),
                    raw,
                    (&raw const buf).cast(),
                    1,
                    addr_ptr,
                    Some(udp_send_done),
                )
            };
            if rc < 0 {
                // SAFETY: `uv_udp_send` failed synchronously so `udp_send_done` will not run.
                drop(unsafe { Box::from_raw(req_ptr) });
                luv_result(Err(UvError(rc)), &[], |()| Ok(SteelVal::Void))
            } else {
                Ok(SteelVal::BoolV(true))
            }
        })
    });

    // TTY (6)
    register_uv_fn!(module, "uv/new-tty", 2, 2, |args| {
        let fd: i32 = integer(&args[0])?;
        let readable = bool::from_steelval(&args[1])?;
        if let Err(e) = crate::runtime_rs::uv::ensure_main_loop() {
            return luv_result(Err(e), &[], |()| Ok(SteelVal::Void));
        }
        let mut storage = Box::new(TtyStorage([MaybeUninit::uninit(); 512]));
        let raw_ptr = storage.as_mut() as *mut TtyStorage as *mut c_void;
        // SAFETY: `ensure_main_loop` verified the main loop; `storage` exceeds `sizeof(uv_tty_t)`.
        let rc = unsafe { ffi::uv_tty_init(raw_main_loop(), raw_ptr, fd, i32::from(readable)) };
        luv_result(UvError::from_status(rc), &[], |_| {
            TtyHandle(Rc::new(TtyOwner(RefCell::new(Some((
                storage,
                super::register_walk_handle("tty"),
            ))))))
            .into_steelval()
        })
    });
    register_uv_fn!(module, "uv/tty-set-mode", 2, 2, |args| {
        let handle = TtyHandle::from_steelval(&args[0])?;
        let mode = parse_tty_mode(&args[1])?;
        let mut guard = handle.0.0.borrow_mut();
        let (raw, _) = guard
            .as_mut()
            .ok_or_else(|| invalid("tty handle is closed"))?;
        let raw_ptr = raw.as_mut() as *mut TtyStorage as *mut c_void;
        // SAFETY: `raw_ptr` is a live `uv_tty_t`.
        let rc = unsafe { ffi::uv_tty_set_mode(raw_ptr, mode) };
        luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
    });
    register_uv_fn!(module, "uv/tty-reset-mode", 0, 0, |_args| {
        // SAFETY: `uv_tty_reset_mode` takes no arguments and resets terminal mode globally.
        let rc = unsafe { ffi::uv_tty_reset_mode() };
        luv_result(UvError::from_status(rc), &[], |_| Ok(SteelVal::IntV(0)))
    });
    register_uv_fn!(module, "uv/tty-get-winsize", 1, 1, |args| {
        let handle = TtyHandle::from_steelval(&args[0])?;
        let mut guard = handle.0.0.borrow_mut();
        let (raw, _) = guard
            .as_mut()
            .ok_or_else(|| invalid("tty handle is closed"))?;
        let raw_ptr = raw.as_mut() as *mut TtyStorage as *mut c_void;
        let mut w = 0i32;
        let mut h = 0i32;
        // SAFETY: `raw_ptr` is a live `uv_tty_t` and `w`, `h` are writable `i32` outputs.
        let rc = unsafe { ffi::uv_tty_get_winsize(raw_ptr, &mut w, &mut h) };
        luv_result(UvError::from_status(rc), &[], |_| {
            Ok(SteelVal::ListV(
                vec![SteelVal::IntV(w as isize), SteelVal::IntV(h as isize)].into(),
            ))
        })
    });
    register_uv_fn!(module, "uv/tty-set-vterm-state", 1, 1, |args| {
        let state = parse_vterm_state(&args[0])?;
        // SAFETY: `uv_tty_set_vterm_state` accepts a scalar enum value.
        unsafe { ffi::uv_tty_set_vterm_state(state) };
        Ok(SteelVal::Void)
    });
    register_uv_fn!(module, "uv/tty-get-vterm-state", 0, 0, |_args| {
        let mut state = 0i32;
        // SAFETY: `state` is a writable `i32` output.
        let rc = unsafe { ffi::uv_tty_get_vterm_state(&mut state) };
        luv_result(UvError::from_status(rc), &[], |_| {
            let label = if state == 0 {
                "supported"
            } else {
                "unsupported"
            };
            Ok(SteelVal::StringV(label.into()))
        })
    });
}
