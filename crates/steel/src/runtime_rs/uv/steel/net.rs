//! Steel bindings for `vim.uv` signal, poll, getnameinfo, TCP-extra, Pipe-extra,
//! and Stream APIs (26 non-overlapping functions).
//!
//! Registered directly as `"uv/<name>"` in `rvim/uv` via `register_uv_fn!` so
//! `tests/steel/lua_parity_matrix.py` detects them without editing `uv.scm`.

use super::{
    Result, RootedCallback, absent, bytes, field, handles, integer, invalid, lua_bytes, luv_result,
    signal_number, string, uv,
};
use crate::ffi::libuv as ffi;
use crate::runtime_rs::uv::{
    backend::libuv::raw_main_loop,
    error::{UvError, UvResult},
    signal::{self, SignalId},
    stream, work,
};
use ::steel::{
    SteelVal,
    rvals::{Custom, FromSteelVal, IntoSteelVal},
    steel_vm::builtin::{Arity, BuiltInModule},
};
use core::ffi::{CStr, c_char, c_void};
use core::mem::MaybeUninit;
use core::ptr;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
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
// Signal handle wrapper
// ---------------------------------------------------------------------------

struct SignalOwner(SignalId, super::WalkToken);

impl Drop for SignalOwner {
    fn drop(&mut self) {
        signal::signal_close(self.0);
    }
}

#[derive(Clone)]
struct SignalHandle(Rc<SignalOwner>);

impl Custom for SignalHandle {}

// ---------------------------------------------------------------------------
// Poll handle wrapper (libuv `uv_poll_t` on the editor main loop)
// ---------------------------------------------------------------------------

const UV_READABLE: i32 = 1;
const UV_WRITABLE: i32 = 2;
const UV_DISCONNECT: i32 = 4;
const UV_PRIORITIZED: i32 = 8;

fn parse_poll_events(spec: &str) -> Result<i32> {
    let mut mask = 0i32;
    for b in spec.bytes() {
        match b {
            b'r' => mask |= UV_READABLE,
            b'w' => mask |= UV_WRITABLE,
            b'd' => mask |= UV_DISCONNECT,
            b'p' => mask |= UV_PRIORITIZED,
            _ => return Err(invalid(format!("invalid poll event string: {spec}"))),
        }
    }
    if mask == 0 {
        return Err(invalid("empty poll event string"));
    }
    Ok(mask)
}

fn format_poll_events(events: i32) -> &'static str {
    match events & (UV_READABLE | UV_WRITABLE | UV_DISCONNECT | UV_PRIORITIZED) {
        1 => "r",
        2 => "w",
        3 => "rw",
        4 => "d",
        5 => "rd",
        6 => "wd",
        7 => "rwd",
        8 => "p",
        9 => "rp",
        10 => "wp",
        11 => "rwp",
        12 => "dp",
        13 => "rdp",
        14 => "wdp",
        15 => "rwdp",
        _ => "",
    }
}

#[repr(C, align(16))]
struct PollStorage([MaybeUninit<u8>; 256]);

struct PollInner {
    raw: Box<PollStorage>,
    callback: Option<Box<RootedCallback>>,
    closing: bool,
    _walk: super::WalkToken,
}

unsafe extern "C" fn poll_close_cb(handle: *mut c_void) {
    // SAFETY: `handle` was allocated by `Box::into_raw(Box<PollStorage>)` in `PollHandle`.
    let ptr = handle.cast::<PollStorage>();
    // SAFETY: libuv guarantees close_cb runs once after all poll callbacks have completed.
    drop(unsafe { Box::from_raw(ptr) });
}

unsafe extern "C" fn poll_event_cb(handle: *mut c_void, status: i32, events: i32) {
    // SAFETY: `uv_handle_get_data` returns the `*const RootedCallback` installed by `poll_start`.
    let data = unsafe { ffi::uv_handle_get_data(handle) };
    if data.is_null() {
        return;
    }
    // SAFETY: `data` points to the live `RootedCallback` owned by `PollInner::callback`.
    let cb = unsafe { &*(data.cast::<RootedCallback>()) };
    let err = if status < 0 {
        // SAFETY: libuv returns a static NUL-terminated error name.
        let name = unsafe { CStr::from_ptr(ffi::uv_err_name(status).cast()) };
        string(name)
    } else {
        SteelVal::Void
    };
    let ev = SteelVal::StringV(format_poll_events(events).into());
    cb.fast(&[err, ev]);
}

struct PollOwner(std::cell::RefCell<Option<PollInner>>);

impl Drop for PollOwner {
    fn drop(&mut self) {
        if let Some(mut inner) = self.0.borrow_mut().take()
            && !inner.closing
        {
            inner.closing = true;
            let raw_ptr = Box::into_raw(inner.raw).cast::<c_void>();
            // SAFETY: `raw_ptr` is an initialized `uv_poll_t` on the main loop; clear data
            // before closing so no callback fires after `inner.callback` is dropped.
            unsafe {
                ffi::uv_handle_set_data(raw_ptr, ptr::null_mut());
                let _ = ffi::uv_poll_stop(raw_ptr);
                ffi::uv_close(raw_ptr, Some(poll_close_cb));
            }
        }
    }
}

#[derive(Clone)]
struct PollHandle(Rc<PollOwner>);

impl Custom for PollHandle {}

fn new_poll_impl(fd: i32, socket: bool) -> UvResult<PollHandle> {
    crate::runtime_rs::uv::ensure_main_loop()?;
    let mut storage = Box::new(PollStorage([MaybeUninit::uninit(); 256]));
    let raw_ptr = storage.as_mut() as *mut PollStorage as *mut c_void;
    // SAFETY: `ensure_main_loop` verified the main loop is live on this thread; `storage` is
    // 16-byte aligned with 256 bytes (exceeding `sizeof(uv_poll_t)` on Unix/Windows).
    let status = unsafe {
        let loop_ = raw_main_loop();
        if socket {
            ffi::uv_poll_init_socket(loop_, raw_ptr, fd)
        } else {
            ffi::uv_poll_init(loop_, raw_ptr, fd)
        }
    };
    UvError::from_status(status)?;
    // SAFETY: `raw_ptr` is now an initialized `uv_poll_t`.
    unsafe { ffi::uv_handle_set_data(raw_ptr, ptr::null_mut()) };
    Ok(PollHandle(Rc::new(PollOwner(std::cell::RefCell::new(
        Some(PollInner {
            raw: storage,
            callback: None,
            closing: false,
            _walk: super::register_walk_handle("poll"),
        }),
    )))))
}

// ---------------------------------------------------------------------------
// getnameinfo helper
// ---------------------------------------------------------------------------

#[cfg(target_os = "macos")]
#[repr(C)]
struct SockAddrIn {
    sin_len: u8,
    sin_family: u8,
    sin_port: u16,
    sin_addr: [u8; 4],
    sin_zero: [u8; 8],
}

#[cfg(not(target_os = "macos"))]
#[repr(C)]
struct SockAddrIn {
    sin_family: u16,
    sin_port: u16,
    sin_addr: [u8; 4],
    sin_zero: [u8; 8],
}

#[cfg(target_os = "macos")]
#[repr(C)]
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
struct SockAddrIn6 {
    sin6_family: u16,
    sin6_port: u16,
    sin6_flowinfo: u32,
    sin6_addr: [u8; 16],
    sin6_scope_id: u32,
}

fn posix_getnameinfo(ip: IpAddr, port: u16, flags: i32) -> UvResult<(String, String)> {
    let mut host_buf = [0u8; 1025];
    let mut serv_buf = [0u8; 32];
    let rc = match ip {
        IpAddr::V4(v4) => {
            #[cfg(target_os = "macos")]
            let sa = SockAddrIn {
                sin_len: core::mem::size_of::<SockAddrIn>() as u8,
                sin_family: 2,
                sin_port: port.to_be(),
                sin_addr: v4.octets(),
                sin_zero: [0; 8],
            };
            #[cfg(not(target_os = "macos"))]
            let sa = SockAddrIn {
                sin_family: 2,
                sin_port: port.to_be(),
                sin_addr: v4.octets(),
                sin_zero: [0; 8],
            };
            // SAFETY: `sa`, `host_buf`, and `serv_buf` are valid live buffers with exact sizes.
            unsafe {
                crate::ffi::libc_ext::getnameinfo(
                    (&raw const sa).cast(),
                    core::mem::size_of::<SockAddrIn>() as u32,
                    host_buf.as_mut_ptr().cast(),
                    host_buf.len() as u32,
                    serv_buf.as_mut_ptr().cast(),
                    serv_buf.len() as u32,
                    flags,
                )
            }
        }
        IpAddr::V6(v6) => {
            #[cfg(target_os = "macos")]
            let sa = SockAddrIn6 {
                sin6_len: core::mem::size_of::<SockAddrIn6>() as u8,
                sin6_family: 30,
                sin6_port: port.to_be(),
                sin6_flowinfo: 0,
                sin6_addr: v6.octets(),
                sin6_scope_id: 0,
            };
            #[cfg(not(target_os = "macos"))]
            let sa = SockAddrIn6 {
                sin6_family: 10,
                sin6_port: port.to_be(),
                sin6_flowinfo: 0,
                sin6_addr: v6.octets(),
                sin6_scope_id: 0,
            };
            // SAFETY: `sa`, `host_buf`, and `serv_buf` are valid live buffers with exact sizes.
            unsafe {
                crate::ffi::libc_ext::getnameinfo(
                    (&raw const sa).cast(),
                    core::mem::size_of::<SockAddrIn6>() as u32,
                    host_buf.as_mut_ptr().cast(),
                    host_buf.len() as u32,
                    serv_buf.as_mut_ptr().cast(),
                    serv_buf.len() as u32,
                    flags,
                )
            }
        }
    };
    if rc != 0 {
        return Err(UvError::from_status(-22).unwrap_err());
    }
    // SAFETY: On success `getnameinfo` writes NUL-terminated strings into `host_buf` and `serv_buf`.
    let host = unsafe { CStr::from_ptr(host_buf.as_ptr().cast()) }
        .to_string_lossy()
        .into_owned();
    let serv = unsafe { CStr::from_ptr(serv_buf.as_ptr().cast()) }
        .to_string_lossy()
        .into_owned();
    Ok((host, serv))
}

fn parse_getnameinfo_addr(val: &SteelVal) -> Result<(IpAddr, u16)> {
    let ip_str = field(val, "ip")?
        .filter(|v| !absent(v))
        .map(String::from_steelval)
        .transpose()?;
    let port: u16 = field(val, "port")?
        .filter(|v| !absent(v))
        .map(integer::<u16>)
        .transpose()?
        .unwrap_or(0);
    let ip = match ip_str {
        Some(s) => s
            .parse::<IpAddr>()
            .map_err(|_| invalid(format!("uv/getnameinfo: invalid ip address '{s}'")))?,
        None => {
            let fam = field(val, "family")?
                .filter(|v| !absent(v))
                .map(String::from_steelval)
                .transpose()?;
            if fam.as_deref() == Some("inet6") {
                IpAddr::V6(Ipv6Addr::UNSPECIFIED)
            } else {
                IpAddr::V4(Ipv4Addr::UNSPECIFIED)
            }
        }
    };
    Ok((ip, port))
}

fn parse_pipe_chmod_flags(val: &SteelVal) -> Result<i32> {
    if let SteelVal::IntV(n) = val {
        return Ok(*n as i32);
    }
    let s = String::from_steelval(val)?;
    match s.as_str() {
        "r" => Ok(1),
        "w" => Ok(2),
        "rw" | "wr" => Ok(3),
        _ => Err(invalid(format!("uv/pipe-chmod: invalid mode '{s}'"))),
    }
}

fn parse_pipe_bind2_flags(val: Option<&SteelVal>) -> Result<u32> {
    match val {
        None | Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) => Ok(0),
        Some(SteelVal::IntV(n)) => Ok(*n as u32),
        Some(SteelVal::HashMapV(_)) => {
            let no_trunc = field(val.unwrap(), "no_truncate")?
                .filter(|v| !absent(v))
                .map(bool::from_steelval)
                .transpose()?
                .unwrap_or(false);
            Ok(if no_trunc { 1 } else { 0 })
        }
        _ => Ok(0),
    }
}

fn stream_write_queue_size_impl(val: &SteelVal) -> Result<SteelVal> {
    if let Ok(id) = handles::tcp_id(val) {
        luv_result(
            stream::tcp_get_write_queue_size(id),
            &[],
            IntoSteelVal::into_steelval,
        )
    } else if let Ok(id) = handles::pipe_id(val) {
        luv_result(
            stream::pipe_get_write_queue_size(id),
            &[],
            IntoSteelVal::into_steelval,
        )
    } else {
        Err(invalid("expected a TCP or pipe stream handle"))
    }
}

fn stream_set_blocking_impl(val: &SteelVal, blocking: bool) -> Result<SteelVal> {
    if let Ok(id) = handles::tcp_id(val) {
        luv_result(stream::tcp_set_blocking(id, blocking), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    } else if let Ok(id) = handles::pipe_id(val) {
        luv_result(stream::pipe_set_blocking(id, blocking), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    } else {
        Err(invalid("expected a TCP or pipe stream handle"))
    }
}

// ---------------------------------------------------------------------------
// Module registration (26 non-overlapping vim.uv APIs)
// ---------------------------------------------------------------------------

pub(super) fn register(module: &mut BuiltInModule) {
    // 1. DNS: getnameinfo (1)
    register_uv_fn!(module, "uv/getnameinfo", 1, 2, |args| {
        let (ip, port) = parse_getnameinfo_addr(&args[0])?;
        let cb = args
            .get(1)
            .filter(|v| !absent(v))
            .map(RootedCallback::new)
            .transpose()?;
        if let Some(callback) = cb {
            uv(work::queue_work(
                move || posix_getnameinfo(ip, port, 0),
                move |res| match res {
                    Ok(Ok((host, serv))) => {
                        callback.fast(&[SteelVal::Void, host.into(), serv.into()]);
                    }
                    Ok(Err(e)) => callback.fast(&[
                        super::error_text(e).into(),
                        SteelVal::BoolV(false),
                        SteelVal::BoolV(false),
                    ]),
                    Err(e) => callback.fast(&[
                        super::error_text(e).into(),
                        SteelVal::BoolV(false),
                        SteelVal::BoolV(false),
                    ]),
                },
            ))?;
            Ok(SteelVal::BoolV(true))
        } else {
            luv_result(posix_getnameinfo(ip, port, 0), &[], |(host, serv)| {
                Ok(SteelVal::ListV(vec![host.into(), serv.into()].into()))
            })
        }
    });

    // 2. Signal (4)
    register_uv_fn!(module, "uv/new-signal", 0, 0, |_args| {
        luv_result(signal::signal_new(), &[], |id| {
            SignalHandle(Rc::new(SignalOwner(
                id,
                super::register_walk_handle("signal"),
            )))
            .into_steelval()
        })
    });
    register_uv_fn!(module, "uv/signal-start", 3, 3, |args| {
        let handle = SignalHandle::from_steelval(&args[0])?;
        let signum = signal_number(Some(&args[1]))?;
        let callback = RootedCallback::new(&args[2])?;
        luv_result(
            signal::signal_start(handle.0.0, signum, move |sig| {
                callback.fast(&[SteelVal::IntV(sig as isize)]);
            }),
            &[],
            |()| Ok(SteelVal::IntV(0)),
        )
    });
    register_uv_fn!(module, "uv/signal-start-oneshot", 3, 3, |args| {
        let handle = SignalHandle::from_steelval(&args[0])?;
        let id = handle.0.0;
        let signum = signal_number(Some(&args[1]))?;
        let callback = RootedCallback::new(&args[2])?;
        luv_result(
            signal::signal_start(id, signum, move |sig| {
                let _ = signal::signal_stop(id);
                callback.fast(&[SteelVal::IntV(sig as isize)]);
            }),
            &[],
            |()| Ok(SteelVal::IntV(0)),
        )
    });
    register_uv_fn!(module, "uv/signal-stop", 1, 1, |args| {
        let handle = SignalHandle::from_steelval(&args[0])?;
        luv_result(signal::signal_stop(handle.0.0), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });

    // 3. Poll (4)
    register_uv_fn!(module, "uv/new-poll", 1, 1, |args| {
        let fd: i32 = integer(&args[0])?;
        luv_result(new_poll_impl(fd, false), &[], IntoSteelVal::into_steelval)
    });
    register_uv_fn!(module, "uv/new-socket-poll", 1, 1, |args| {
        let fd: i32 = integer(&args[0])?;
        luv_result(new_poll_impl(fd, true), &[], IntoSteelVal::into_steelval)
    });
    register_uv_fn!(module, "uv/poll-start", 3, 3, |args| {
        let handle = PollHandle::from_steelval(&args[0])?;
        let events_str = String::from_steelval(&args[1])?;
        let events = parse_poll_events(&events_str)?;
        let callback = Box::new(RootedCallback::new(&args[2])?);
        let mut guard = handle.0.0.borrow_mut();
        let inner = guard
            .as_mut()
            .ok_or_else(|| invalid("poll handle is closed"))?;
        let cb_ptr = (&*callback as *const RootedCallback) as *mut c_void;
        inner.callback = Some(callback);
        let raw_ptr = inner.raw.as_mut() as *mut PollStorage as *mut c_void;
        // SAFETY: `raw_ptr` is an initialized `uv_poll_t` owned by `inner`; `cb_ptr` stays live
        // in `inner.callback` until stopped or dropped.
        let status = unsafe {
            ffi::uv_handle_set_data(raw_ptr, cb_ptr);
            ffi::uv_poll_start(raw_ptr, events, poll_event_cb)
        };
        luv_result(UvError::from_status(status), &[], |_| Ok(SteelVal::IntV(0)))
    });
    register_uv_fn!(module, "uv/poll-stop", 1, 1, |args| {
        let handle = PollHandle::from_steelval(&args[0])?;
        let mut guard = handle.0.0.borrow_mut();
        let inner = guard
            .as_mut()
            .ok_or_else(|| invalid("poll handle is closed"))?;
        let raw_ptr = inner.raw.as_mut() as *mut PollStorage as *mut c_void;
        // SAFETY: `raw_ptr` is an initialized `uv_poll_t`; clear data before dropping callback.
        let status = unsafe {
            ffi::uv_handle_set_data(raw_ptr, ptr::null_mut());
            ffi::uv_poll_stop(raw_ptr)
        };
        inner.callback = None;
        luv_result(UvError::from_status(status), &[], |_| Ok(SteelVal::IntV(0)))
    });

    // 4. TCP extra (5)
    register_uv_fn!(module, "uv/tcp-open", 2, 2, |args| {
        let id = handles::tcp_id(&args[0])?;
        let sock: i32 = integer(&args[1])?;
        luv_result(stream::tcp_open(id, sock), &[], |()| Ok(SteelVal::IntV(0)))
    });
    register_uv_fn!(module, "uv/tcp-nodelay", 2, 2, |args| {
        let id = handles::tcp_id(&args[0])?;
        let enable = bool::from_steelval(&args[1])?;
        luv_result(stream::tcp_nodelay(id, enable), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    register_uv_fn!(module, "uv/tcp-keepalive", 2, 3, |args| {
        let id = handles::tcp_id(&args[0])?;
        let enable = bool::from_steelval(&args[1])?;
        let delay: u32 = args
            .get(2)
            .filter(|v| !absent(v))
            .map(integer::<u32>)
            .transpose()?
            .unwrap_or(0);
        luv_result(stream::tcp_keepalive(id, enable, delay), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    register_uv_fn!(module, "uv/tcp-simultaneous-accepts", 2, 2, |args| {
        let id = handles::tcp_id(&args[0])?;
        let enable = bool::from_steelval(&args[1])?;
        luv_result(stream::tcp_simultaneous_accepts(id, enable), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    register_uv_fn!(module, "uv/tcp-close-reset", 1, 2, |args| {
        let id = handles::tcp_id(&args[0])?;
        let cb = args
            .get(1)
            .filter(|v| !absent(v))
            .map(RootedCallback::new)
            .transpose()?;
        let res = stream::tcp_close_reset(id);
        if res.is_ok()
            && let Some(callback) = cb
        {
            callback.fast(&[]);
        }
        luv_result(res, &[], |()| Ok(SteelVal::IntV(0)))
    });

    // 5. Pipe extra (8)
    register_uv_fn!(module, "uv/pipe-bind2", 2, 3, |args| {
        let id = handles::pipe_id(&args[0])?;
        let name = bytes(&args[1])?;
        let flags = parse_pipe_bind2_flags(args.get(2))?;
        luv_result(stream::pipe_bind2(id, &name, flags), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    register_uv_fn!(module, "uv/pipe-chmod", 2, 2, |args| {
        let id = handles::pipe_id(&args[0])?;
        let flags = parse_pipe_chmod_flags(&args[1])?;
        luv_result(stream::pipe_chmod(id, flags), &[], |()| {
            Ok(SteelVal::IntV(0))
        })
    });
    register_uv_fn!(module, "uv/pipe-connect2", 2, 4, |args| {
        let id = handles::pipe_id(&args[0])?;
        let name = bytes(&args[1])?;
        let (flags, cb_arg) = match args.len() {
            2 => (0u32, None),
            3 => {
                if RootedCallback::new(&args[2]).is_ok() {
                    (0u32, Some(&args[2]))
                } else {
                    (parse_pipe_bind2_flags(Some(&args[2]))?, None)
                }
            }
            _ => (parse_pipe_bind2_flags(Some(&args[2]))?, Some(&args[3])),
        };
        let completion = cb_arg
            .filter(|v| !absent(v))
            .map(|v| {
                let cb = RootedCallback::new(v)?;
                Ok::<stream::StreamCompletion, ::steel::SteelErr>(Box::new(move |res| match res {
                    Ok(()) => cb.fast(&[SteelVal::Void]),
                    Err(e) => cb.fast(&[super::error_text(e).into()]),
                }))
            })
            .transpose()?;
        luv_result(
            stream::pipe_connect2(id, &name, flags, completion),
            &[],
            |_| Ok(SteelVal::BoolV(true)),
        )
    });
    register_uv_fn!(module, "uv/pipe-getsockname", 1, 1, |args| {
        let id = handles::pipe_id(&args[0])?;
        luv_result(stream::pipe_getsockname(id), &[], |b| Ok(lua_bytes(b)))
    });
    register_uv_fn!(module, "uv/pipe-getpeername", 1, 1, |args| {
        let id = handles::pipe_id(&args[0])?;
        luv_result(stream::pipe_getpeername(id), &[], |b| Ok(lua_bytes(b)))
    });
    register_uv_fn!(module, "uv/pipe-pending-count", 1, 1, |args| {
        let id = handles::pipe_id(&args[0])?;
        luv_result(stream::pipe_pending_count(id), &[], |n| {
            Ok(SteelVal::IntV(n as isize))
        })
    });
    register_uv_fn!(module, "uv/pipe-pending-instances", 2, 2, |args| {
        let id = handles::pipe_id(&args[0])?;
        let count: i32 = integer(&args[1])?;
        luv_result(stream::pipe_pending_instances(id, count), &[], |()| {
            Ok(SteelVal::Void)
        })
    });
    register_uv_fn!(module, "uv/pipe-pending-type", 1, 1, |args| {
        let id = handles::pipe_id(&args[0])?;
        luv_result(stream::pipe_pending_type(id), &[], |name| {
            Ok(name.map_or(SteelVal::Void, |s| SteelVal::StringV(s.into())))
        })
    });

    // 6. Stream (4)
    register_uv_fn!(module, "uv/get-write-queue-size", 1, 1, |args| {
        stream_write_queue_size_impl(&args[0])
    });
    register_uv_fn!(module, "uv/stream-get-write-queue-size", 1, 1, |args| {
        stream_write_queue_size_impl(&args[0])
    });
    register_uv_fn!(module, "uv/set-blocking", 2, 2, |args| {
        let blocking = bool::from_steelval(&args[1])?;
        stream_set_blocking_impl(&args[0], blocking)
    });
    register_uv_fn!(module, "uv/stream-set-blocking", 2, 2, |args| {
        let blocking = bool::from_steelval(&args[1])?;
        stream_set_blocking_impl(&args[0], blocking)
    });
}
