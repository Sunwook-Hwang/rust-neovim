use super::{
    Result, RootedCallback, absent, bind, bytes, field, integer, invalid, lua_bytes, luv_result,
    path, record, signal_number, string,
};
use crate::runtime_rs::uv::{
    self,
    error::{UvError, UvResult},
    fs_event::{self, FsEventFlags, FsEventId},
    process::{self, ProcessId, SpawnOptions, StdioSpec},
    stream::{self, PipeId, StreamCompletion, StreamRequest, TcpId},
    timer::{self, TimerId},
};
use ::steel::{
    SteelVal,
    rvals::{Custom, CustomType, FromSteelVal, IntoSteelVal},
    steel_vm::builtin::{Arity, BuiltInModule},
};
use std::{
    cell::RefCell,
    ffi::{CStr, CString, OsString},
    net::SocketAddr,
    path::PathBuf,
    rc::Rc,
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Id {
    Timer(TimerId),
    Tcp(TcpId),
    Pipe(PipeId),
    Process(ProcessId, i32),
    FsEvent(FsEventId),
}

impl Id {
    fn close(self) {
        match self {
            Self::Timer(id) => timer::timer_close(id),
            Self::Tcp(id) => stream::tcp_close(id),
            Self::Pipe(id) => stream::pipe_close(id),
            Self::Process(id, _) => process::close(id),
            Self::FsEvent(id) => fs_event::fs_event_close(id),
        }
    }

    fn is_closing(self) -> bool {
        match self {
            Self::Timer(id) => timer::timer_is_closing(id),
            Self::Tcp(id) => stream::tcp_is_closing(id),
            Self::Pipe(id) => stream::pipe_is_closing(id),
            Self::Process(id, _) => process::is_closing(id),
            Self::FsEvent(id) => fs_event::fs_event_is_closing(id),
        }
    }

    fn kind_name(self) -> &'static str {
        match self {
            Self::Timer(_) => "timer",
            Self::Tcp(_) => "tcp",
            Self::Pipe(_) => "pipe",
            Self::Process(_, _) => "process",
            Self::FsEvent(_) => "fs_event",
        }
    }
}

struct Owner(Id, RefCell<Option<super::WalkToken>>);

impl Owner {
    fn close(&self) {
        let _ = self.1.borrow_mut().take();
        self.0.close();
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.close();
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
    let walk = RefCell::new(Some(super::register_walk_handle(id.kind_name())));
    Handle(Rc::new(Owner(id, walk))).into_steelval()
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

pub(super) fn tcp_id(value: &SteelVal) -> Result<TcpId> {
    match Handle::from_steelval(value)?.0.0 {
        Id::Tcp(id) => Ok(id),
        _ => Err(invalid("expected a TCP handle")),
    }
}

pub(super) fn pipe_id(value: &SteelVal) -> Result<PipeId> {
    match Handle::from_steelval(value)?.0.0 {
        Id::Pipe(id) => Ok(id),
        _ => Err(invalid("expected a pipe handle")),
    }
}

fn spawn_stdio(value: &SteelVal) -> Result<StdioSpec> {
    match value {
        SteelVal::Void | SteelVal::BoolV(false) => Ok(StdioSpec::Ignore),
        SteelVal::IntV(_) => Ok(StdioSpec::InheritFd(i64::from_steelval(value)? as i32)),
        _ => match Handle::from_steelval(value)?.0.0 {
            Id::Pipe(id) => Ok(StdioSpec::Pipe(id)),
            Id::Tcp(id) => Ok(StdioSpec::Tcp(id)),
            _ => Err(invalid(
                "stdio entries must be nil, stream handles, or integer fds",
            )),
        },
    }
}

fn spawn_field<'a>(options: &'a SteelVal, key: &str) -> Result<Option<&'a SteelVal>> {
    Ok(field(options, key)?.filter(|value| !matches!(value, SteelVal::Void)))
}

fn spawn_strings(value: &SteelVal) -> Result<Vec<CString>> {
    Vec::<SteelVal>::from_steelval(value)?
        .iter()
        .map(path)
        .collect()
}

fn emit_read(callback: &RootedCallback, result: UvResult<Option<&[u8]>>) {
    match result {
        Ok(Some(data)) => callback.fast(&[SteelVal::Void, lua_bytes(data.to_vec())]),
        Ok(None) => callback.fast(&[SteelVal::Void, SteelVal::BoolV(false)]),
        Err(error) => callback.fast(&[error_name(error), SteelVal::BoolV(false)]),
    }
}

fn spawn(args: &[SteelVal]) -> Result<SteelVal> {
    let options = &args[1];
    if !matches!(options, SteelVal::HashMapV(_)) {
        return Err(invalid("expected a spawn options table"));
    }
    let mut argv = vec![path(&args[0])?];
    if let Some(arguments) = spawn_field(options, "args")? {
        argv.extend(spawn_strings(arguments)?);
    }
    let cwd = spawn_field(options, "cwd")?.map(path).transpose()?;
    let env = spawn_field(options, "env")?
        .map(spawn_strings)
        .transpose()?;
    let stdio = if let Some(streams) = spawn_field(options, "stdio")? {
        Vec::<SteelVal>::from_steelval(streams)?
            .iter()
            .map(spawn_stdio)
            .collect::<Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let id_option = |key| -> Result<Option<crate::filesystem::operations::Owner>> {
        Ok(spawn_field(options, key)?
            .map(i64::from_steelval)
            .transpose()?
            .map(|id| id as crate::filesystem::operations::Owner))
    };
    let callback = args
        .get(2)
        .filter(|value| !matches!(value, SteelVal::Void))
        .map(RootedCallback::new)
        .transpose()?;
    // Like luv's live handle, an in-flight process is retained while its exit callback is pending.
    let owner = Rc::new(RefCell::new(None::<Handle>));
    let retain_until_exit = Rc::clone(&owner);
    let result = process::spawn(
        SpawnOptions {
            argv: &argv,
            cwd: cwd.as_deref(),
            env: env.as_deref(),
            stdio: &stdio,
            uid: id_option("uid")?,
            gid: id_option("gid")?,
            verbatim: option(options, "verbatim")?,
            detach: option(options, "detached")?,
            hide: option(options, "hide")?,
        },
        move |status| {
            let _owner = retain_until_exit.take();
            if let Some(callback) = callback
                && let Ok(code) = status.code.into_steelval()
            {
                callback.fast(&[code, SteelVal::IntV(status.signal as isize)]);
            }
        },
    );
    luv_result(result, &[], |(id, pid)| {
        let id = Id::Process(id, pid);
        let walk = RefCell::new(Some(super::register_walk_handle(id.kind_name())));
        let handle = Handle(Rc::new(Owner(id, walk)));
        owner.replace(Some(handle.clone()));
        vec![handle.into_steelval()?, SteelVal::IntV(pid as isize)].into_steelval()
    })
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

fn tcp_flag_number(value: f64) -> u32 {
    if value.fract() == 0.0 && value >= i64::MIN as f64 && value < i64::MAX as f64 {
        value as i64 as u32
    } else {
        0
    }
}

fn parse_hex_number(text: &str) -> Option<f64> {
    let unsigned = text.trim_start_matches(['+', '-']);
    if !(unsigned.starts_with("0x") || unsigned.starts_with("0X")) {
        return None;
    }
    let text = CString::new(text).ok()?;
    let start = text.as_ptr().cast::<u8>();
    let mut end = std::ptr::null_mut();
    // SAFETY: start remains a live C string through strtod, which writes only end.
    let result = unsafe { crate::ffi::libc_ext::strtod(start, &mut end) };
    (end.cast_const() == start.wrapping_add(text.to_bytes().len())).then_some(result)
}

fn tcp_family(value: &SteelVal) -> Result<u32> {
    match value {
        SteelVal::IntV(value) => Ok(*value as u32),
        SteelVal::NumV(value) => Ok(tcp_flag_number(*value)),
        SteelVal::StringV(_) => {
            let name = String::from_steelval(value)?;
            let text = name.trim();
            let numeric = text.parse::<f64>().ok().or_else(|| parse_hex_number(text));
            numeric
                .map(tcp_flag_number)
                .or_else(|| stream::tcp_family_flag(&name))
                .ok_or_else(|| invalid(format!("invalid or unknown address family: '{name}'")))
        }
        _ => Err(invalid("expected an address family string or integer")),
    }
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
    bind!(module, "uv-close", 1, 2, |args| {
        if let Ok(loop_handle) = super::loop_ops::LoopHandle::from_steelval(&args[0]) {
            if loop_handle.is_closing() {
                return Err(invalid("handle is already closing"));
            }
            loop_handle.close();
            if let Some(cb_val) = args.get(1).filter(|v| !absent(v)) {
                let cb = RootedCallback::new(cb_val)?;
                let _ = uv::schedule(move || {
                    cb.fast(&[]);
                });
            }
            return Ok(SteelVal::Void);
        }
        let handle = Handle::from_steelval(&args[0])?;
        if handle.0.0.is_closing() {
            return Err(invalid("handle is already closing"));
        }
        handle.0.close();
        if let Some(cb_val) = args.get(1).filter(|v| !absent(v)) {
            let cb = RootedCallback::new(cb_val)?;
            let _ = uv::schedule(move || {
                cb.fast(&[]);
            });
        }
        Ok(SteelVal::Void)
    });
    bind!(module, "uv-is-closing", 1, 1, |args| {
        if let Ok(loop_handle) = super::loop_ops::LoopHandle::from_steelval(&args[0]) {
            return Ok(SteelVal::BoolV(loop_handle.is_closing()));
        }
        Ok(SteelVal::BoolV(
            Handle::from_steelval(&args[0])?.0.0.is_closing(),
        ))
    });
    fn handle_type_fn(args: &[SteelVal]) -> Result<SteelVal> {
        if let Ok(loop_handle) = super::loop_ops::LoopHandle::from_steelval(&args[0]) {
            return Ok(loop_handle.kind_name().to_owned().into());
        }
        Ok(Handle::from_steelval(&args[0])?
            .0
            .0
            .kind_name()
            .to_owned()
            .into())
    }
    bind!(module, "uv-get-type", 1, 1, |args| { handle_type_fn(args) });
    bind!(module, "uv-handle-get-type", 1, 1, |args| {
        handle_type_fn(args)
    });
    module.register_native_fn("uv-spawn", spawn, Arity::AtLeast(2));
    bind!(module, "uv-process-get-pid", 1, 1, |args| {
        match Handle::from_steelval(&args[0])?.0.0 {
            Id::Process(_, pid) => Ok(SteelVal::IntV(pid as isize)),
            _ => Err(invalid("expected a process handle")),
        }
    });
    bind!(module, "uv-process-kill", 1, 2, |args| {
        let Id::Process(id, _) = Handle::from_steelval(&args[0])?.0.0 else {
            return Err(invalid("expected a process handle"));
        };
        status(process::kill(id, signal_number(args.get(1))?))
    });
    module.register_native_fn(
        "uv-new-timer",
        |_| luv_result(timer::timer_new(), &[], |id| handle(Id::Timer(id))),
        Arity::AtLeast(0),
    );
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
    bind!(module, "uv-timer-get-repeat", 1, 1, |args| {
        luv_result(timer::timer_get_repeat(timer_id(&args[0])?), &[], |rep| {
            (rep as i64).into_steelval()
        })
    });
    bind!(module, "uv-timer-due-in", 1, 1, |args| {
        luv_result(timer::timer_due_in(timer_id(&args[0])?), &[], |due| {
            (due as i64).into_steelval()
        })
    });

    module.register_native_fn(
        "uv-new-fs-event",
        |_| luv_result(fs_event::fs_event_new(), &[], |id| handle(Id::FsEvent(id))),
        Arity::AtLeast(0),
    );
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
    bind!(module, "uv-fs-event-getpath", 1, 1, |args| {
        luv_result(
            fs_event::fs_event_getpath(fs_event_id(&args[0])?),
            &[],
            |bytes| Ok(lua_bytes(bytes)),
        )
    });

    module.register_native_fn(
        "uv-new-pipe",
        |args| {
            let ipc = match args.first() {
                None | Some(SteelVal::Void) => false,
                Some(SteelVal::BoolV(ipc)) => *ipc,
                Some(_) => return Err(invalid("expected a boolean or nil for pipe IPC")),
            };
            luv_result(stream::pipe_new_with_ipc(ipc), &[], |id| {
                handle(Id::Pipe(id))
            })
        },
        Arity::AtLeast(0),
    );
    bind!(module, "uv-pipe-open", 2, 2, |args| {
        status(stream::pipe_open(
            pipe_id(&args[0])?,
            i64::from_steelval(&args[1])? as i32,
        ))
    });
    bind!(module, "uv-pipe-bind", 2, 2, |args| {
        status(stream::pipe_bind(pipe_id(&args[0])?, &path(&args[1])?))
    });
    bind!(module, "uv-pipe-connect", 2, 3, |args| {
        request(
            stream::pipe_connect_tracked(
                pipe_id(&args[0])?,
                &path(&args[1])?,
                optional_completion(args.get(2))?,
            ),
            "uv_connect_t",
        )
    });
    bind!(module, "uv-pipe-listen", 3, 3, |args| {
        let callback = RootedCallback::new(&args[2])?;
        status(stream::pipe_listen(
            pipe_id(&args[0])?,
            i64::from_steelval(&args[1])? as i32,
            move |result| emit_status(&callback, result),
        ))
    });
    bind!(module, "uv-pipe-accept", 2, 2, |args| {
        let server = pipe_id(&args[0])?;
        match Handle::from_steelval(&args[1])?.0.0 {
            Id::Pipe(client) => status(stream::pipe_accept(server, client)),
            Id::Tcp(client) => status(stream::pipe_accept_tcp(server, client)),
            _ => Err(invalid("expected a stream handle")),
        }
    });
    bind!(module, "uv-pipe-read-start", 2, 2, |args| {
        let callback = RootedCallback::new(&args[1])?;
        status(stream::pipe_read_start(pipe_id(&args[0])?, move |result| {
            emit_read(&callback, result)
        }))
    });
    bind!(module, "uv-pipe-read-stop", 1, 1, |args| {
        let id = pipe_id(&args[0])?;
        if stream::pipe_is_closing(id) {
            return status(Ok(()));
        }
        status(stream::pipe_read_stop(id))
    });
    bind!(module, "uv-pipe-write", 2, 3, |args| {
        request(
            stream::pipe_write_tracked(
                pipe_id(&args[0])?,
                &write_bytes(&args[1])?,
                optional_completion(args.get(2))?,
            ),
            "uv_write_t",
        )
    });
    bind!(module, "uv-pipe-shutdown", 1, 2, |args| {
        request(
            stream::pipe_shutdown_tracked(pipe_id(&args[0])?, optional_completion(args.get(1))?),
            "uv_shutdown_t",
        )
    });
    module.register_native_fn(
        "uv-new-tcp",
        |args| {
            let result = match args.first() {
                None | Some(SteelVal::Void) => stream::tcp_new(),
                Some(family) => stream::tcp_new_with_flags(tcp_family(family)?),
            };
            luv_result(result, &[], |id| handle(Id::Tcp(id)))
        },
        Arity::AtLeast(0),
    );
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
        status(stream::tcp_read_start(tcp_id(&args[0])?, move |result| {
            emit_read(&callback, result)
        }))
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
