//! D-backed transports (`_transport.lua`): `TransportRun` over
//! `runtime_rs::process` and `TransportConnect` over TCP / pipe streams.
//!
//! D callbacks may run in fast context. Server bytes hop to the main loop
//! (`uv::schedule`) before reaching [`state::on_read`], as `rpc.lua`
//! `schedule_wrap`s its dispatchers. Schedule exit on the same queue to
//! process already-read messages before removing the client.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{CStr, CString, OsString};
use std::net::SocketAddr;
use std::rc::Rc;

use super::ClientId;
use super::inspect::inspect_str;
use super::log;
use super::state::{self, LogLevel};
use super::transport::{Connect, ReadEvent, SpawnSpec, Spawner, Transport};
use crate::runtime_rs::process::{self, EnvMode, ProcessCallbacks, ProcessId, SpawnOptions};
use crate::runtime_rs::uv::{self, error::UvError, os, stream};

/// luv's error string: `"<NAME>: <message>"`.
pub(crate) fn uv_err_text(err: UvError) -> String {
    // SAFETY: libuv returns static NUL-terminated strings for any error code.
    unsafe {
        let name = CStr::from_ptr(err.name_ptr().cast()).to_string_lossy();
        let msg = CStr::from_ptr(err.message_ptr().cast()).to_string_lossy();
        format!("{name}: {msg}")
    }
}

fn schedule_read(client: ClientId, event: ReadEvent) {
    let _ = uv::schedule(move || state::on_read(client, event));
}

fn read_event(result: Result<Option<&[u8]>, UvError>) -> ReadEvent {
    match result {
        Ok(Some(bytes)) => ReadEvent::Data(bytes.to_vec()),
        Ok(None) => ReadEvent::Eof,
        Err(err) => ReadEvent::Error(uv_err_text(err)),
    }
}

/// The editor's [`Spawner`]: `vim.lsp.rpc.start` → `TransportRun:run`.
pub(crate) struct UvSpawner;

struct RunTransport {
    id: ProcessId,
    /// `sysobj:is_closing()`: set once the process exited.
    exited: Rc<Cell<bool>>,
}

impl Transport for RunTransport {
    fn write(&mut self, bytes: &[u8]) {
        let _ = process::process_write(self.id, bytes);
    }
    fn is_closing(&self) -> bool {
        self.exited.get()
    }
    fn terminate(&mut self) {
        let _ = process::process_kill(self.id, 15);
    }
}

impl Spawner for UvSpawner {
    fn spawn(&self, client: ClientId, spec: &SpawnSpec) -> Result<Box<dyn Transport>, String> {
        let cmd0 = spec.argv.first().cloned().unwrap_or_default();
        let stderr_cmd = cmd0.clone();
        let exited = Rc::new(Cell::new(false));
        let exited_cb = exited.clone();
        let callbacks = ProcessCallbacks {
            stdout: Box::new(move |result| schedule_read(client, read_event(result))),
            stderr: Box::new(move |result| {
                if let Ok(Some(chunk)) = result {
                    let chunk = String::from_utf8_lossy(chunk);
                    log::error(&[
                        "rpc".into(),
                        (&stderr_cmd).into(),
                        "stderr".into(),
                        (&*chunk).into(),
                    ]);
                }
            }),
            exit: Box::new(move |code, signal| {
                exited_cb.set(true);
                let _ = uv::schedule(move || state::on_exit(client, code, signal));
            }),
        };
        let options = SpawnOptions {
            argv: spec.argv.iter().map(OsString::from).collect(),
            cwd: spec.cwd.clone(),
            env: spec.env.clone().map_or(EnvMode::Inherit, EnvMode::Merge),
            detached: spec.detached,
        };
        match process::spawn(options, callbacks) {
            Ok((id, _pid)) => Ok(Box::new(RunTransport { id, exited })),
            // `vim.system`'s `spawn` error text (without Lua's source prefix).
            Err(err) => {
                let err = uv_err_text(err);
                Err(match &spec.cwd {
                    Some(cwd) if !cwd.exists() => format!("{err} (cwd): '{}'", cwd.display()),
                    _ if !super::api::executable(&cmd0) => format!("{err} (cmd): '{cmd0}'"),
                    _ => err,
                })
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Handle {
    Tcp(stream::TcpId),
    Pipe(stream::PipeId),
}

impl Handle {
    fn write(self, bytes: &[u8]) -> Result<(), UvError> {
        match self {
            Handle::Tcp(id) => stream::tcp_write(id, bytes, None),
            Handle::Pipe(id) => stream::pipe_write(id, bytes, None),
        }
    }
    fn shutdown_and_close(self) {
        match self {
            Handle::Tcp(id) => {
                let _ = stream::tcp_shutdown(id, |_| {});
                stream::tcp_close(id);
            }
            Handle::Pipe(id) => {
                let _ = stream::pipe_shutdown(id, |_| {});
                stream::pipe_close(id);
            }
        }
    }
}

/// `vim.ringbuf(10)`: keeps the newest ten messages.
const MSGBUF_SIZE: usize = 10;

struct ConnectState {
    client: ClientId,
    handle: Handle,
    connected: bool,
    closing: bool,
    msgbuf: VecDeque<Vec<u8>>,
}

#[derive(Clone)]
struct ConnectTransport(Rc<RefCell<ConnectState>>);

impl Transport for ConnectTransport {
    fn write(&mut self, bytes: &[u8]) {
        let mut st = self.0.borrow_mut();
        if st.connected {
            if let Err(err) = st.handle.write(bytes)
                && !st.closing
            {
                let err = uv_err_text(err);
                log::error(&["Error on handle:write: %q".into(), (&err).into()]);
            }
            return;
        }
        if st.msgbuf.len() == MSGBUF_SIZE {
            st.msgbuf.pop_front();
        }
        st.msgbuf.push_back(bytes.to_vec());
    }
    fn is_closing(&self) -> bool {
        self.0.borrow().closing
    }
    /// `TransportConnect:terminate`. Upstream calls `on_exit(0, 0)` inline;
    /// this runs under the client state borrow, so it is scheduled.
    fn terminate(&mut self) {
        let (handle, client) = {
            let mut st = self.0.borrow_mut();
            if st.closing {
                return;
            }
            st.closing = true;
            (st.handle, st.client)
        };
        handle.shutdown_and_close();
        let _ = uv::schedule(move || state::on_exit(client, 0, 0));
    }
}

fn on_connect(transport: &ConnectTransport, address: &str, result: Result<(), UvError>) {
    if let Err(err) = result {
        let msg = format!(
            "Could not connect to {address}, reason: {}",
            inspect_str(&uv_err_text(err))
        );
        let _ = uv::schedule(move || state::notify_editor(&msg, Some(LogLevel::Warn)));
        return;
    }
    let (handle, client) = {
        let st = transport.0.borrow();
        (st.handle, st.client)
    };
    // `create_read_loop`: EOF terminates the transport, errors are READ_ERRORs.
    let on_eof = transport.clone();
    let on_read = move |result: Result<Option<&[u8]>, UvError>| match read_event(result) {
        ReadEvent::Eof => {
            let mut t = on_eof.clone();
            let _ = uv::schedule(move || t.terminate());
        }
        event => schedule_read(client, event),
    };
    let _ = match handle {
        Handle::Tcp(id) => stream::tcp_read_start(id, on_read),
        Handle::Pipe(id) => stream::pipe_read_start(id, on_read),
    };
    let pending = {
        let mut st = transport.0.borrow_mut();
        st.connected = true;
        std::mem::take(&mut st.msgbuf)
    };
    for msg in pending {
        let _ = handle.write(&msg);
    }
}

/// `vim.lsp.rpc.connect(host_or_path, port)`: a `cmd` that connects to a
/// TCP port (`port = Some`) or a named pipe / Unix socket.
pub(crate) fn connect(host_or_path: String, port: Option<u16>) -> Connect {
    Rc::new(move |client| {
        let handle = match port {
            Some(_) => Handle::Tcp(
                stream::tcp_new().map_err(|_| "Could not create new TCP socket".to_string())?,
            ),
            None => Handle::Pipe(
                stream::pipe_new().map_err(|_| "Pipe could not be opened.".to_string())?,
            ),
        };
        let transport = ConnectTransport(Rc::new(RefCell::new(ConnectState {
            client,
            handle,
            connected: false,
            closing: false,
            msgbuf: VecDeque::new(),
        })));
        let address = match port {
            Some(port) => format!("{host_or_path}:{port}"),
            None => host_or_path.clone(),
        };
        let name = CString::new(host_or_path.as_str()).map_err(|e| e.to_string())?;
        let t = transport.clone();
        let submitted = match (handle, port) {
            (Handle::Pipe(id), _) => {
                stream::pipe_connect(id, &name, move |r| on_connect(&t, &address, r))
            }
            (Handle::Tcp(id), Some(port)) => {
                // `uv.getaddrinfo(host)`, then connect to its first address.
                os::getaddrinfo_async(
                    Some(&name),
                    None,
                    os::AddrHints { stream: true },
                    move |resolved| match resolved.map(|a| a.first().copied()) {
                        Ok(Some(addr)) => {
                            let addr = SocketAddr::new(addr.ip(), port);
                            let t2 = t.clone();
                            let callback_address = address.clone();
                            if let Err(err) = stream::tcp_connect(id, addr, move |r| {
                                on_connect(&t2, &callback_address, r)
                            }) {
                                on_connect(&t, &address, Err(err));
                            }
                        }
                        Ok(None) => on_connect(&t, &address, Err(UvError::from_sys_error(22))),
                        Err(err) => on_connect(&t, &address, Err(err)),
                    },
                )
            }
            (Handle::Tcp(_), None) => unreachable!("a TCP handle is created only with a port"),
        };
        submitted.map_err(uv_err_text)?;
        Ok(Box::new(transport) as Box<dyn Transport>)
    })
}
