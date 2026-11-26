use super::{
    Result, RootedCallback, absent, bind, bytes, field, integer, invalid, lua_bytes, luv_result,
    path, record, string,
};
use crate::runtime_rs::uv::{
    self,
    error::{UvError, UvResult},
    fs_event::{self, FsEventFlags, FsEventId},
    stream::{self, StreamCompletion, StreamRequest, TcpId},
    timer::{self, TimerId},
};
use ::steel::{
    SteelVal,
    rvals::{Custom, CustomType, FromSteelVal, IntoSteelVal},
    steel_vm::builtin::BuiltInModule,
};
use std::{
    ffi::{CStr, OsString},
    net::SocketAddr,
    path::PathBuf,
    rc::Rc,
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Id {
    Timer(TimerId),
    Tcp(TcpId),
    FsEvent(FsEventId),
}

impl Id {
    fn close(self) {
        match self {
            Self::Timer(id) => timer::timer_close(id),
            Self::Tcp(id) => stream::tcp_close(id),
            Self::FsEvent(id) => fs_event::fs_event_close(id),
        }
    }

    fn is_closing(self) -> bool {
        match self {
            Self::Timer(id) => timer::timer_is_closing(id),
            Self::Tcp(id) => stream::tcp_is_closing(id),
            Self::FsEvent(id) => fs_event::fs_event_is_closing(id),
        }
    }
}

struct Owner(Id);

impl Drop for Owner {
    fn drop(&mut self) {
        self.0.close();
    }
}

#[derive(Clone)]
struct Handle(Rc<Owner>);

impl Custom for Handle {
    fn equality_hint(&self, other: &dyn CustomType) -> bool {
        other
            .as_any_ref()
            .downcast_ref::<Self>()
            .is_some_and(|other| self.0.0 == other.0.0)
    }
}

#[derive(Clone)]
struct Request {
    kind: &'static str,
    request: StreamRequest,
}

impl Custom for Request {
    fn equality_hint(&self, other: &dyn CustomType) -> bool {
        other
            .as_any_ref()
            .downcast_ref::<Self>()
            .is_some_and(|other| self.request.same_request(&other.request))
    }

    fn fmt(&self) -> Option<std::result::Result<String, std::fmt::Error>> {
        let phase = if self.request.is_pending() {
            "pending"
        } else {
            "complete"
        };
        Some(Ok(format!("#<{} {phase}>", self.kind)))
    }
}

fn handle(id: Id) -> Result<SteelVal> {
    Handle(Rc::new(Owner(id))).into_steelval()
}

fn request(result: UvResult<StreamRequest>, kind: &'static str) -> Result<SteelVal> {
    luv_result(result, &[], |request| {
        Request { kind, request }.into_steelval()
    })
}

fn timer_id(value: &SteelVal) -> Result<TimerId> {
    match Handle::from_steelval(value)?.0.0 {
        Id::Timer(id) => Ok(id),
        _ => Err(invalid("expected a timer handle")),
    }
}

fn tcp_id(value: &SteelVal) -> Result<TcpId> {
    match Handle::from_steelval(value)?.0.0 {
        Id::Tcp(id) => Ok(id),
        _ => Err(invalid("expected a TCP handle")),
    }
}

fn fs_event_id(value: &SteelVal) -> Result<FsEventId> {
    match Handle::from_steelval(value)?.0.0 {
        Id::FsEvent(id) => Ok(id),
        _ => Err(invalid("expected a filesystem event handle")),
    }
}

fn os_path(value: &SteelVal) -> Result<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        Ok(OsString::from_vec(bytes(value)?).into())
    }
    #[cfg(not(unix))]
    {
        String::from_utf8(bytes(value)?)
            .map(Into::into)
            .map_err(|_| invalid("invalid path"))
    }
}

fn os_name(name: OsString) -> SteelVal {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt as _;
        lua_bytes(name.into_vec())
    }
    #[cfg(not(unix))]
    {
        name.to_string_lossy().into_owned().into()
    }
}

fn socket_address(host: &SteelVal, port: &SteelVal) -> Result<SocketAddr> {
    let host = path(host)?;
    let port = i64::from_steelval(port)? as i32;
    stream::parse_tcp_address(&host, port).map_err(|_| {
        invalid(format!(
            "Invalid IP address or port [{}:{port}]",
            host.to_string_lossy()
        ))
    })
}

fn socket_name(address: SocketAddr) -> Result<SteelVal> {
    record([
        ("ip", address.ip().to_string().into()),
        ("port", SteelVal::IntV(address.port() as isize)),
        (
            "family",
            if address.is_ipv4() { "inet" } else { "inet6" }
                .to_owned()
                .into(),
        ),
    ])
}

fn option(value: &SteelVal, key: &str) -> Result<bool> {
    Ok(field(value, key)?.is_some_and(|v| !absent(v)))
}

fn status(result: UvResult<()>) -> Result<SteelVal> {
    luv_result(result, &[], |()| Ok(SteelVal::IntV(0)))
}

fn error_name(error: UvError) -> SteelVal {
    // SAFETY: error.name_ptr() returns a libuv-owned NUL-terminated error name.
    string(unsafe { CStr::from_ptr(error.name_ptr().cast()) })
}

fn emit_status(callback: &RootedCallback, result: UvResult<()>) {
    callback.fast(&[result.err().map_or(SteelVal::Void, error_name)]);
}

fn completion(value: &SteelVal) -> Result<StreamCompletion> {
    let callback = RootedCallback::new(value)?;
    Ok(Box::new(move |result| emit_status(&callback, result)))
}

fn optional_completion(value: Option<&SteelVal>) -> Result<Option<StreamCompletion>> {
    value
        .filter(|value| !absent(value))
        .map(completion)
        .transpose()
}

fn write_bytes(value: &SteelVal) -> Result<Vec<u8>> {
    if let Ok(data) = bytes(value) {
        return Ok(data);
    }
    let mut data = Vec::new();
    for part in Vec::<SteelVal>::from_steelval(value)? {
        data.extend(bytes(&part)?);
    }
    Ok(data)
}

pub(super) fn register(module: &mut BuiltInModule) {
    bind!(module, "uv-close", 1, 1, |args| {
        let id = Handle::from_steelval(&args[0])?.0.0;
        if id.is_closing() {
            return Err(invalid("handle is already closing"));
        }
        id.close();
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-is-closing", 1, 1, |args| {
        Ok(SteelVal::BoolV(
            Handle::from_steelval(&args[0])?.0.0.is_closing(),
        ))
    });
    bind!(module, "uv-new-timer", 0, 0, |args| {
        luv_result(timer::timer_new(), &[], |id| handle(Id::Timer(id)))
    });
    bind!(module, "uv-timer-start", 4, 4, |args| {
        let callback = RootedCallback::new(&args[3])?;
        status(timer::timer_start(
            timer_id(&args[0])?,
            i64::from_steelval(&args[1])? as u64,
            i64::from_steelval(&args[2])? as u64,
            move || callback.fast(&[]),
        ))
    });
    bind!(module, "uv-timer-stop", 1, 1, |args| {
        let id = timer_id(&args[0])?;
        if timer::timer_is_closing(id) {
            return status(Ok(()));
        }
        status(timer::timer_stop(id))
    });
    bind!(module, "uv-timer-again", 1, 1, |args| {
        status(timer::timer_again(timer_id(&args[0])?))
    });
    bind!(module, "uv-timer-set-repeat", 2, 2, |args| {
        let id = timer_id(&args[0])?;
        let repeat = i64::from_steelval(&args[1])? as u64;
        if timer::timer_is_closing(id) {
            return Ok(SteelVal::Void);
        }
        luv_result(timer::timer_set_repeat(id, repeat), &[], |()| {
            Ok(SteelVal::Void)
        })
    });
    bind!(module, "uv-timer-due-in", 1, 1, |args| {
        luv_result(timer::timer_due_in(timer_id(&args[0])?), &[], |due| {
            (due as i64).into_steelval()
        })
    });

    bind!(module, "uv-new-fs-event", 0, 0, |args| {
        luv_result(fs_event::fs_event_new(), &[], |id| handle(Id::FsEvent(id)))
    });
    bind!(module, "uv-fs-event-start", 4, 4, |args| {
        if !matches!(&args[2], SteelVal::HashMapV(_)) {
            return Err(invalid("expected a filesystem event flags table"));
        }
        let flags = FsEventFlags {
            watch_entry: option(&args[2], "watch_entry")?,
            stat: option(&args[2], "stat")?,
            recursive: option(&args[2], "recursive")?,
        };
        let callback = RootedCallback::new(&args[3])?;
        status(fs_event::fs_event_start(
            fs_event_id(&args[0])?,
            &os_path(&args[1])?,
            flags,
            move |result| {
                let (error, name, rename, change) = match result {
                    Ok((name, kind)) => (
                        SteelVal::Void,
                        name.map_or(SteelVal::Void, os_name),
                        kind.rename,
                        kind.change,
                    ),
                    Err(error) => (error_name(error), SteelVal::Void, false, false),
                };
                if let Ok(flags) = record(
                    [("rename", rename), ("change", change)]
                        .into_iter()
                        .filter(|(_, flag)| *flag)
                        .map(|(name, _)| (name, SteelVal::BoolV(true))),
                ) {
                    callback.fast(&[error, name, flags]);
                }
            },
        ))
    });
    bind!(module, "uv-fs-event-stop", 1, 1, |args| {
        let id = fs_event_id(&args[0])?;
        if fs_event::fs_event_is_closing(id) {
            return status(Ok(()));
        }
        status(fs_event::fs_event_stop(id))
    });

    bind!(module, "uv-new-tcp", 0, 0, |args| {
        luv_result(stream::tcp_new(), &[], |id| handle(Id::Tcp(id)))
    });
    bind!(module, "uv-tcp-bind", 3, 3, |args| {
        status(stream::tcp_bind(
            tcp_id(&args[0])?,
            socket_address(&args[1], &args[2])?,
        ))
    });
    bind!(module, "uv-tcp-getsockname", 1, 1, |args| {
        luv_result(stream::tcp_getsockname(tcp_id(&args[0])?), &[], socket_name)
    });
    bind!(module, "uv-tcp-getpeername", 1, 1, |args| {
        luv_result(stream::tcp_getpeername(tcp_id(&args[0])?), &[], socket_name)
    });
    bind!(module, "uv-tcp-get-write-queue-size", 1, 1, |args| {
        luv_result(
            stream::tcp_get_write_queue_size(tcp_id(&args[0])?),
            &[],
            IntoSteelVal::into_steelval,
        )
    });
    bind!(module, "uv-tcp-listen", 3, 3, |args| {
        let callback = RootedCallback::new(&args[2])?;
        status(stream::tcp_listen(
            tcp_id(&args[0])?,
            integer(&args[1])?,
            move |result| emit_status(&callback, result),
        ))
    });
    bind!(module, "uv-tcp-accept", 2, 2, |args| {
        status(stream::tcp_accept(tcp_id(&args[0])?, tcp_id(&args[1])?))
    });
    bind!(module, "uv-tcp-connect", 4, 4, |args| {
        request(
            stream::tcp_connect_tracked(
                tcp_id(&args[0])?,
                socket_address(&args[1], &args[2])?,
                completion(&args[3])?,
            ),
            "uv_connect_t",
        )
    });
    bind!(module, "uv-tcp-connect-host", 3, 3, |args| {
        let callback = RootedCallback::new(&args[2])?;
        luv_result(
            uv::tcp_connect_host(&path(&args[0])?, integer(&args[1])?, move |result| {
                callback.luv_result(result, &[], |id| handle(Id::Tcp(id)));
            }),
            &[],
            |()| Ok(SteelVal::BoolV(true)),
        )
    });
    bind!(module, "uv-tcp-read-start", 2, 2, |args| {
        let callback = RootedCallback::new(&args[1])?;
        status(stream::tcp_read_start(
            tcp_id(&args[0])?,
            move |result| match result {
                Ok(Some(data)) => callback.fast(&[SteelVal::Void, lua_bytes(data.to_vec())]),
                Ok(None) => callback.fast(&[]),
                Err(error) => callback.fast(&[error_name(error)]),
            },
        ))
    });
    bind!(module, "uv-tcp-read-stop", 1, 1, |args| {
        let id = tcp_id(&args[0])?;
        if stream::tcp_is_closing(id) {
            return status(Ok(()));
        }
        status(stream::tcp_read_stop(id))
    });
    bind!(module, "uv-tcp-write", 2, 3, |args| {
        request(
            stream::tcp_write_tracked(
                tcp_id(&args[0])?,
                &write_bytes(&args[1])?,
                optional_completion(args.get(2))?,
            ),
            "uv_write_t",
        )
    });
    bind!(module, "uv-tcp-shutdown", 1, 2, |args| {
        request(
            stream::tcp_shutdown_tracked(tcp_id(&args[0])?, optional_completion(args.get(1))?),
            "uv_shutdown_t",
        )
    });
}
