//! Transports to a language server (`_transport.lua`).
//!
//! The write side is the [`Transport`] trait. The read side is not a trait:
//! whoever owns the connection delivers stdout chunks to
//! [`super::state::on_read`] and the exit to [`super::state::on_exit`], both
//! from a safe point on the main loop (`uv::schedule`, mirroring `rpc.lua`'s
//! `schedule_wrap`). The D-backed impl is a thin adapter: `spawn` maps
//! [`SpawnSpec`] onto `process::SpawnOptions`, its stdout callback schedules
//! `on_read`, its exit callback schedules `on_exit`, and the trait methods
//! call `process_write` / `process_kill(id, 15)` / the closing state.

use std::path::PathBuf;
use std::rc::Rc;

use super::ClientId;

/// Write side of one connection (`vim.lsp.rpc.Transport`).
pub(crate) trait Transport {
    /// Queues framed bytes. Never blocks; a dead peer is not an error here.
    fn write(&mut self, bytes: &[u8]);
    /// `TransportRun:is_closing`: the process handle is gone or closing.
    fn is_closing(&self) -> bool;
    /// `TransportRun:terminate`: SIGTERM for a process, close for a stream.
    fn terminate(&mut self);
}

/// One chunk from the server, as D delivers it.
#[derive(Debug)]
pub(crate) enum ReadEvent {
    Data(Vec<u8>),
    Eof,
    Error(String),
}

/// `vim.lsp.rpc.start(cmd, dispatchers, extra_spawn_params)` arguments.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SpawnSpec {
    pub(crate) argv: Vec<String>,
    pub(crate) cwd: Option<PathBuf>,
    /// `vim.system{env=}`: `Some` merges into the inherited environment
    /// (and sets `NVIM`); `None` inherits it unchanged.
    pub(crate) env: Option<Vec<(String, String)>>,
    /// Defaults to true off Windows, as `_transport.lua` does.
    pub(crate) detached: bool,
}

/// Starts server processes. The editor installs the D-backed one; tests
/// install [`test_support::ProcessSpawner`].
pub(crate) trait Spawner {
    fn spawn(&self, client: ClientId, spec: &SpawnSpec) -> Result<Box<dyn Transport>, String>;
}

/// A `cmd` function: returns a connected transport for the new client.
pub(crate) type Connect = Rc<dyn Fn(ClientId) -> Result<Box<dyn Transport>, String>>;

/// `config.cmd`: an argv to spawn, or a function returning a connected
/// transport (`vim.lsp.rpc.connect(...)` or an in-process server).
#[derive(Clone)]
pub(crate) enum Cmd {
    Argv(Vec<String>),
    Connect(Connect),
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Transports for `cargo test`: an in-memory one and a `std::process` one.

    use std::cell::RefCell;
    use std::io::{Read, Write};
    use std::process::{Child, ChildStdin, Command, Stdio};
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::{Duration, Instant};

    use super::{ReadEvent, SpawnSpec, Spawner, Transport};
    use crate::runtime_rs::lsp::{ClientId, state};

    /// Everything a [`MemoryTransport`] saw; the test plays the server.
    #[derive(Default)]
    pub(crate) struct MemoryWire {
        pub(crate) written: Vec<u8>,
        pub(crate) terminated: bool,
        pub(crate) closing: bool,
    }

    pub(crate) struct MemoryTransport(pub(crate) Rc<RefCell<MemoryWire>>);

    impl Transport for MemoryTransport {
        fn write(&mut self, bytes: &[u8]) {
            self.0.borrow_mut().written.extend_from_slice(bytes);
        }
        fn is_closing(&self) -> bool {
            self.0.borrow().closing
        }
        fn terminate(&mut self) {
            self.0.borrow_mut().terminated = true;
        }
    }

    impl MemoryWire {
        /// Drains and decodes every framed message written so far.
        pub(crate) fn take_messages(&mut self) -> Vec<crate::runtime_rs::lsp::json::Json> {
            let mut framer = crate::runtime_rs::lsp::rpc::Framer::default();
            let bytes = std::mem::take(&mut self.written);
            framer
                .feed(&bytes)
                .into_iter()
                .map(|b| crate::runtime_rs::lsp::json::Json::parse(&b.unwrap()).unwrap())
                .collect()
        }
    }

    pub(crate) enum Event {
        Read(ClientId, ReadEvent),
        Exit(ClientId, i64, i32),
    }

    /// Spawns real processes; reader threads post events that [`pump`] delivers.
    pub(crate) struct ProcessSpawner {
        pub(crate) events: Sender<Event>,
    }

    pub(crate) fn process_spawner() -> (ProcessSpawner, Receiver<Event>) {
        let (events, rx) = channel();
        (ProcessSpawner { events }, rx)
    }

    struct ProcessTransport {
        stdin: Option<ChildStdin>,
        pid: u32,
        exited: Arc<AtomicBool>,
    }

    impl Transport for ProcessTransport {
        fn write(&mut self, bytes: &[u8]) {
            if let Some(stdin) = &mut self.stdin
                && (stdin.write_all(bytes).is_err() || stdin.flush().is_err())
            {
                self.stdin = None;
            }
        }
        fn is_closing(&self) -> bool {
            self.exited.load(Ordering::SeqCst)
        }
        fn terminate(&mut self) {
            let _ = Command::new("kill")
                .arg("-TERM")
                .arg(self.pid.to_string())
                .status();
        }
    }

    impl Spawner for ProcessSpawner {
        fn spawn(&self, client: ClientId, spec: &SpawnSpec) -> Result<Box<dyn Transport>, String> {
            let (program, args) = spec.argv.split_first().ok_or("empty cmd")?;
            let mut command = Command::new(program);
            command
                .args(args)
                .envs(spec.env.iter().flatten().cloned())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            if let Some(cwd) = &spec.cwd {
                command.current_dir(cwd);
            }
            let mut child: Child = command.spawn().map_err(|e| e.to_string())?;
            let pid = child.id();
            let stdin = child.stdin.take();
            let mut stdout = child.stdout.take().expect("piped stdout");
            let events = self.events.clone();
            let exited = Arc::new(AtomicBool::new(false));
            let exited_flag = exited.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                loop {
                    match stdout.read(&mut buf) {
                        Ok(0) => {
                            let _ = events.send(Event::Read(client, ReadEvent::Eof));
                            break;
                        }
                        Ok(n) => {
                            let chunk = buf[..n].to_vec();
                            let _ = events.send(Event::Read(client, ReadEvent::Data(chunk)));
                        }
                        Err(e) => {
                            let _ =
                                events.send(Event::Read(client, ReadEvent::Error(e.to_string())));
                            break;
                        }
                    }
                }
                let (code, signal) = match child.wait() {
                    Ok(status) => {
                        use std::os::unix::process::ExitStatusExt;
                        (
                            i64::from(status.code().unwrap_or(0)),
                            status.signal().unwrap_or(0),
                        )
                    }
                    Err(_) => (-1, 0),
                };
                exited_flag.store(true, Ordering::SeqCst);
                let _ = events.send(Event::Exit(client, code, signal));
            });
            Ok(Box::new(ProcessTransport { stdin, pid, exited }))
        }
    }

    /// Delivers events to the LSP state until `done()` holds or `timeout` passes.
    /// Returns whether `done()` held.
    pub(crate) fn pump(
        rx: &Receiver<Event>,
        timeout: Duration,
        mut done: impl FnMut() -> bool,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            crate::runtime_rs::lsp::state::test_support::run_scheduled();
            if done() {
                return true;
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            match rx.recv_timeout(left.min(Duration::from_millis(20))) {
                Ok(Event::Read(id, ev)) => state::on_read(id, ev),
                Ok(Event::Exit(id, code, signal)) => state::on_exit(id, code, signal),
                Err(_) => {}
            }
        }
    }
}
