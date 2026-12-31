#![allow(dead_code, unused_imports)]

use std::path::Path;

// Only needed to type-check the unrelated declarations in ffi::libuv.
mod filesystem {
    #[repr(C)]
    pub struct Stat([u64; 20]);

    pub mod operations {
        #[cfg(unix)]
        pub type Owner = u32;
        #[cfg(windows)]
        pub type Owner = u8;
    }
}

#[path = "libuv_ffi.rs"]
pub(crate) mod libuv_ffi;

mod ffi {
    pub(crate) use crate::libuv_ffi as libuv;
}

mod event {
    pub(crate) mod libuv_proc {
        pub(crate) mod retired {
            pub(crate) unsafe fn reovim_server_primary() -> *const u8 {
                c"/test/rvi.sock".as_ptr().cast()
            }
        }
    }
}

// The runtime probe uses real libuv and substitutes only editor globals and reporting.
mod script {
    use std::cell::{Cell, RefCell};

    thread_local! {
        static FAST: Cell<bool> = const { Cell::new(false) };
        static ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) struct FastCallbackGuard(bool);

    impl FastCallbackGuard {
        pub(crate) fn enter() -> Self {
            Self(FAST.replace(true))
        }
    }

    impl Drop for FastCallbackGuard {
        fn drop(&mut self) {
            FAST.set(self.0);
        }
    }

    pub(crate) fn in_fast_callback() -> bool {
        FAST.get()
    }

    pub(crate) mod native {
        pub(crate) fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
            payload
                .downcast_ref::<&str>()
                .map(|message| (*message).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".to_owned())
        }
    }

    pub(crate) fn queue_error(prefix: &str, message: &str) {
        ERRORS.with_borrow_mut(|errors| errors.push(format!("{prefix}: {message}")));
    }

    pub(crate) fn flush_errors() {
        assert!(!in_fast_callback());
        for error in ERRORS.with_borrow_mut(std::mem::take) {
            eprintln!("{error}");
        }
    }
}

mod runtime_rs {
    pub(crate) mod process;

    pub(crate) mod uv {
        pub(crate) mod error;
        pub(crate) mod fs_event;
        pub(crate) mod process;
        mod registry;
        pub(crate) mod signal;
        pub(crate) mod stream;
        pub(crate) mod timer;

        pub(crate) fn ensure_main_loop() -> error::UvResult<()> {
            backend::libuv::handles::with_loop(|_| Ok(()))
        }

        pub(crate) fn poll_main(_timeout: i64) -> error::UvResult<bool> {
            backend::libuv::handles::with_loop(|loop_| {
                // SAFETY: the initialized fixture loop is owned by this thread.
                unsafe {
                    crate::libuv_ffi::uv_run(loop_, 2);
                }
                crate::script::flush_errors();
                std::thread::sleep(std::time::Duration::from_millis(1));
                Ok(true)
            })
        }

        pub(crate) use backend::libuv::handles::work::queue_work;
        pub(crate) use timer::timer_once;

        pub(crate) fn discard_scheduled() {}

        pub(crate) mod backend {
            pub(crate) mod libuv {
                use crate::ffi::libuv as ffi;
                use core::ffi::c_void;

                pub(crate) mod handles;
                pub(crate) mod process;

                pub(crate) fn error_message(error: i32) -> *const u8 {
                    // SAFETY: libuv accepts an integer error code.
                    unsafe { ffi::uv_strerror(error) }
                }

                pub(crate) mod os {
                    pub(crate) fn error_name(error: i32) -> *const u8 {
                        // SAFETY: libuv accepts an integer error code.
                        unsafe { super::ffi::uv_err_name(error) }
                    }
                }

                pub(crate) fn translate_sys_error(error: i32) -> i32 {
                    // SAFETY: libuv accepts an integer error code.
                    unsafe { ffi::uv_translate_sys_error(error) }
                }

                #[repr(align(16))]
                struct Aligned([u8; 4096]);
                static mut FIXTURE_LOOP: Aligned = Aligned([0; 4096]);

                pub(crate) fn raw_main_loop() -> *mut c_void {
                    (&raw mut FIXTURE_LOOP).cast()
                }
            }
        }
    }
}

use runtime_rs::uv::{
    backend::libuv::{
        handles::{attach_if_main, close_if_main},
        raw_main_loop,
    },
    fs_event::*,
    queue_work,
    signal::*,
    stream::*,
    timer::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

struct Fixture;

impl Fixture {
    fn start() -> Self {
        // SAFETY: this fixture runs on one thread and the static holds a uv_loop_t.
        unsafe {
            assert!(libuv_ffi::uv_loop_size() <= 4096);
            assert_eq!(libuv_ffi::uv_loop_init(raw_main_loop()), 0);
        }
        attach_if_main(raw_main_loop());
        Self
    }

    #[track_caller]
    fn run_until(&self, ready: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !ready() {
            assert!(Instant::now() < deadline, "libuv operation timed out");
            // SAFETY: the initialized fixture loop is owned by this thread.
            unsafe { libuv_ffi::uv_run(raw_main_loop(), 2) };
            script::flush_errors();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn finish(self) {
        assert!(timer_new().is_ok()); // Keep an idle handle for shutdown to reclaim.
        close_if_main(raw_main_loop());
        assert!(timer_new().is_err());
        // SAFETY: drain the owned close callbacks before closing the initialized loop.
        unsafe {
            libuv_ffi::uv_run(raw_main_loop(), 0);
            assert_eq!(libuv_ffi::uv_loop_close(raw_main_loop()), 0);
        }
        script::flush_errors();
    }
}

struct DropCount(Rc<Cell<usize>>);

impl Drop for DropCount {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

fn timers_and_work(loop_: &Fixture) {
    assert!(std::thread::spawn(|| timer_new().is_err()).join().unwrap());

    let count = Rc::new(Cell::new(0));
    let started = count.clone();
    let id = timer_new().unwrap();
    timer_start(id, 0, 100, move || {
        assert!(script::in_fast_callback());
        started.set(started.get() + 1);
        let started = started.clone();
        // Replace a currently executing repeating callback.
        timer_start(id, 0, 0, move || {
            started.set(started.get() + 1);
            timer_close(id);
            timer_close(id);
            panic!("sentinel timer panic");
        })
        .unwrap();
    })
    .unwrap();

    let done_once = Rc::new(Cell::new(false));
    let fired = done_once.clone();
    timer_once(0, move || fired.set(true)).unwrap();

    let destroyed = Rc::new(Cell::new(0));
    for _ in 0..1024 {
        let id = timer_new().unwrap();
        let tracked = DropCount(destroyed.clone());
        timer_start(id, 0, 0, move || {
            timer_close(id);
            let _tracked = &tracked;
        })
        .unwrap();
    }

    let owner = std::thread::current().id();
    let done = Rc::new(Cell::new(false));
    let completed = done.clone();
    queue_work(
        move || {
            (
                !script::in_fast_callback() && std::thread::current().id() != owner,
                42,
            )
        },
        move |result| {
            completed.set(
                result == Ok((true, 42))
                    && std::thread::current().id() == owner
                    && script::in_fast_callback(),
            );
        },
    )
    .unwrap();

    loop_
        .run_until(|| count.get() >= 2 && done_once.get() && destroyed.get() == 1024 && done.get());
    assert_eq!(count.get(), 2);
    assert!(!script::in_fast_callback());
    assert_ne!(id, timer_new().unwrap());
    assert!(timer_start(id, 0, 0, || {}).is_err());
}

fn tcp(loop_: &Fixture) {
    const BODY_SIZE: usize = 8 * 1024 * 1024;

    let lazy = tcp_new().unwrap();
    assert!(tcp_getsockname(lazy).is_err());
    tcp_close(lazy);
    let inet = tcp_new_with_flags(tcp_family_flag("inet").unwrap()).unwrap();
    assert_eq!(tcp_getsockname(inet).unwrap(), "0.0.0.0:0".parse().unwrap());
    tcp_close(inet);
    if let Ok(inet6) = tcp_new_with_flags(tcp_family_flag("inet6").unwrap()) {
        assert_eq!(tcp_getsockname(inet6).unwrap(), "[::]:0".parse().unwrap());
        tcp_close(inet6);
    }
    assert!(tcp_new_with_flags(u32::MAX).is_err());

    let server = tcp_new().unwrap();
    tcp_bind(server, "127.0.0.1:0".parse().unwrap()).unwrap();
    let address = tcp_getsockname(server).unwrap();
    assert!(address.is_ipv4() && address.port() > 0);

    let stalled = tcp_new().unwrap();
    assert!(tcp_getpeername(stalled).is_err());
    assert!(
        tcp_write_tracked(
            stalled,
            b"no connection",
            Some(Box::new(|_| panic!("completion for rejected write"))),
        )
        .is_err()
    );
    tcp_close(stalled);

    let request = Rc::new(Cell::new(0));
    let received_request = request.clone();
    let peer_address = Rc::new(Cell::new(None));
    let accepted_address = peer_address.clone();
    let outgoing = Rc::new(RefCell::new(Vec::<StreamRequest>::new()));
    let response_requests = outgoing.clone();
    tcp_listen(server, 16, move |result| {
        result.unwrap();
        let peer = tcp_new().unwrap();
        tcp_accept(server, peer).unwrap();
        assert_eq!(tcp_getsockname(peer).unwrap(), address);
        accepted_address.set(Some(tcp_getpeername(peer).unwrap()));
        tcp_close(server);
        let received_request = received_request.clone();
        let response_requests = response_requests.clone();
        tcp_read_start(peer, move |result| {
            let Some(chunk) = result.unwrap() else {
                tcp_close(peer);
                return;
            };
            assert!(chunk.iter().all(|&byte| byte == b'x'));
            let received = received_request.get() + chunk.len();
            received_request.set(received);
            if received == BODY_SIZE {
                let reply = tcp_write_tracked(peer, b"pong", None).unwrap();
                let shutdown = tcp_shutdown_tracked(
                    peer,
                    Some(Box::new(move |result| {
                        result.unwrap();
                        tcp_close(peer);
                    })),
                )
                .unwrap();
                assert!(reply.is_pending());
                assert!(shutdown.is_pending());
                assert!(!reply.same_request(&shutdown));
                response_requests.borrow_mut().extend([reply, shutdown]);
            }
        })
        .unwrap();
    })
    .unwrap();

    let replied = Rc::new(RefCell::new(Vec::new()));
    let eof = Rc::new(Cell::new(false));
    let client = tcp_new().unwrap();
    let received_reply = replied.clone();
    let received_eof = eof.clone();
    let client_address = Rc::new(Cell::new(None));
    let local_address = client_address.clone();
    let submitted = Rc::new(RefCell::new(None::<StreamRequest>));
    let connection = Rc::new(RefCell::new(None::<StreamRequest>));
    let input_write = submitted.clone();
    let tracked_connect = connection.clone();
    let connecting = tcp_connect_tracked(
        client,
        address,
        Box::new(move |result| {
            result.unwrap();
            assert!(!tracked_connect.borrow().as_ref().unwrap().is_pending());
            assert_eq!(tcp_getpeername(client).unwrap(), address);
            local_address.set(Some(tcp_getsockname(client).unwrap()));
            assert_eq!(tcp_get_write_queue_size(client).unwrap(), 0);
            tcp_read_start(client, move |result| match result.unwrap() {
                Some(bytes) => received_reply.borrow_mut().extend_from_slice(bytes),
                None => {
                    tcp_close(client);
                    received_eof.set(true);
                }
            })
            .unwrap();
            let write = tcp_write_tracked(client, &vec![b'x'; BODY_SIZE], None).unwrap();
            assert!(write.is_pending());
            assert!((1..=BODY_SIZE).contains(&tcp_get_write_queue_size(client).unwrap()));
            input_write.replace(Some(write));
        }),
    )
    .unwrap();
    assert!(connecting.is_pending());
    assert!(connecting.same_request(&connecting.clone()));
    connection.replace(Some(connecting.clone()));

    loop_.run_until(|| eof.get());
    assert_eq!(request.get(), BODY_SIZE);
    assert_eq!(&*replied.borrow(), b"pong");
    assert_eq!(peer_address.get(), client_address.get());
    assert!(tcp_is_closing(client));
    assert!(!connecting.is_pending());
    let write = submitted.borrow();
    assert!(!write.as_ref().unwrap().is_pending());
    assert!(!connecting.same_request(write.as_ref().unwrap()));
    let requests = outgoing.borrow();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|request| !request.is_pending()));
}

#[cfg(unix)]
fn pipe(loop_: &Fixture, root: &Path) {
    use std::{
        ffi::CString,
        io::Write,
        os::unix::{ffi::OsStrExt as _, net::UnixListener},
    };
    let path = root.join("pipe");
    let listener = UnixListener::bind(&path).unwrap();
    let sender =
        std::thread::spawn(move || listener.accept().unwrap().0.write_all(b"pipe").unwrap());
    let path = CString::new(path.as_os_str().as_bytes()).unwrap();
    let id = pipe_new().unwrap();
    let received = Rc::new(RefCell::new(Vec::new()));
    let ended = Rc::new(Cell::new(false));
    let read = received.clone();
    let eof = ended.clone();
    pipe_connect(id, &path, move |result| {
        result.unwrap();
        pipe_read_start(id, move |result| match result.unwrap() {
            Some(bytes) => read.borrow_mut().extend_from_slice(bytes),
            None => {
                pipe_close(id);
                eof.set(true);
            }
        })
        .unwrap();
    })
    .unwrap();
    loop_.run_until(|| ended.get());
    sender.join().unwrap();
    assert_eq!(&*received.borrow(), b"pipe");
    assert!(pipe_is_closing(id));
}

#[cfg(unix)]
fn signal(loop_: &Fixture) {
    unsafe extern "C" {
        fn raise(signal: i32) -> i32;
    }

    const SIGINT: i32 = 2;
    let id = signal_new().unwrap();
    let received = Rc::new(Cell::new(0));
    let delivered = received.clone();
    signal_start(id, SIGINT, move |actual| {
        delivered.set(actual);
        signal_stop(id).unwrap();
        signal_close(id);
    })
    .unwrap();
    // SAFETY: a live libuv watcher has installed a handler for this POSIX signal.
    assert_eq!(unsafe { raise(SIGINT) }, 0);
    loop_.run_until(|| received.get() == SIGINT);
}

fn fs_event(loop_: &Fixture, root: &Path) {
    let dir = root.join("watched");
    std::fs::create_dir(&dir).unwrap();
    let id = fs_event_new().unwrap();
    let writer = timer_new().unwrap();
    let changed = Rc::new(Cell::new(false));
    let reported = changed.clone();
    fs_event_start(id, &dir, FsEventFlags::default(), move |result| {
        let (_, kind) = result.unwrap();
        if kind.change || kind.rename {
            reported.set(true);
            fs_event_stop(id).unwrap();
            fs_event_close(id);
            timer_close(writer);
        }
    })
    .unwrap();
    // Some platforms complete watcher registration asynchronously.
    let mut sequence = 0;
    timer_start(writer, 25, 25, move || {
        std::fs::write(dir.join(format!("file-{sequence}")), b"created").unwrap();
        sequence += 1;
    })
    .unwrap();
    loop_.run_until(|| changed.get());
    assert!(fs_event_is_closing(id));
}

#[cfg(unix)]
fn process(loop_: &Fixture) {
    use runtime_rs::process::{
        EnvMode, ProcessCallbacks, SpawnOptions, SystemInput, SystemOptions, process_close,
        process_close_stdin, process_write, spawn, system,
    };
    use std::ffi::OsString;

    let events = Rc::new(RefCell::new(Vec::new()));
    let output = Rc::new(RefCell::new(Vec::new()));
    let errors = Rc::new(RefCell::new(Vec::new()));
    let (status, collected, reported) = (events.clone(), output.clone(), errors.clone());
    let stdout_events = events.clone();
    let stderr_events = events.clone();
    let command = |script: &str| ["/bin/sh", "-c", script].map(OsString::from).to_vec();
    let (id, pid) = spawn(
        SpawnOptions {
            argv: command("cat; printf %s \"$W5_FIXTURE\" >&2; exit 7"),
            cwd: None,
            env: EnvMode::Merge(vec![("W5_FIXTURE".into(), "stderr".into())]),
            detached: false,
        },
        ProcessCallbacks {
            stdout: Box::new(move |chunk| match chunk.unwrap() {
                Some(chunk) => collected.borrow_mut().extend_from_slice(chunk),
                None => stdout_events.borrow_mut().push("stdout eof"),
            }),
            stderr: Box::new(move |chunk| match chunk.unwrap() {
                Some(chunk) => reported.borrow_mut().extend_from_slice(chunk),
                None => stderr_events.borrow_mut().push("stderr eof"),
            }),
            exit: Box::new(move |code, signal| {
                assert_eq!((code, signal), (7, 0));
                let mut events = status.borrow_mut();
                assert_eq!(events.len(), 2);
                events.push("exit");
            }),
        },
    )
    .unwrap();
    assert!(pid > 0);
    process_write(id, b"a").unwrap();
    process_write(id, b"b").unwrap();
    process_close_stdin(id).unwrap();
    loop_.run_until(|| events.borrow().last() == Some(&"exit"));
    assert_eq!(&*output.borrow(), b"ab");
    assert_eq!(&*errors.borrow(), b"stderr");
    assert!(process_write(id, b"late").is_err());
    process_close(id);
    process_close(id);

    let result = system(
        command("cat; printf '\r\n'"),
        SystemOptions {
            stdin: SystemInput::Bytes(b"hello".to_vec()),
            text: true,
            ..SystemOptions::default()
        },
        None,
    )
    .unwrap()
    .wait(Some(1_000))
    .unwrap()
    .unwrap();
    assert_eq!(result.stdout.as_deref(), Some(&b"hello\n"[..]));
    assert_eq!(result.stderr.as_deref(), Some(&b""[..]));

    let (closing, pid) = spawn(
        SpawnOptions {
            argv: command("exec /bin/cat >/dev/null"),
            cwd: None,
            env: EnvMode::Inherit,
            detached: false,
        },
        ProcessCallbacks {
            stdout: Box::new(|_| panic!("stdout callback after process_close")),
            stderr: Box::new(|_| panic!("stderr callback after process_close")),
            exit: Box::new(|_, _| panic!("exit callback after process_close")),
        },
    )
    .unwrap();
    process_close(closing);
    process_close(closing);
    assert!(process_write(closing, b"closed stdin").is_err());
    unsafe extern "C" {
        fn uv_loop_alive(loop_: *const core::ffi::c_void) -> i32;
        fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    }
    loop_.run_until(|| {
        // SAFETY: the fixture loop remains live and is owned by this thread.
        unsafe { uv_loop_alive(raw_main_loop()) == 0 }
    });
    let mut exit_status = 0;
    // SAFETY: WNOHANG checks the child we spawned without blocking.
    assert_eq!(unsafe { waitpid(pid as i32, &mut exit_status, 1) }, -1);

    assert!(
        spawn(
            SpawnOptions {
                argv: vec![OsString::from("/no/such/executable-w5-test")],
                cwd: None,
                env: EnvMode::Inherit,
                detached: false,
            },
            ProcessCallbacks {
                stdout: Box::new(|_| panic!("missing executable stdout callback")),
                stderr: Box::new(|_| panic!("missing executable stderr callback")),
                exit: Box::new(|_, _| panic!("missing executable exit callback")),
            },
        )
        .is_err()
    );
}

#[cfg(unix)]
fn raw_spawn(loop_: &Fixture) {
    use runtime_rs::uv::process::{self, SpawnOptions, StdioSpec};
    use std::{
        io::Read,
        os::{fd::IntoRawFd as _, unix::net::UnixStream},
    };

    let output = pipe_new_with_ipc(false).unwrap();
    let ipc = pipe_new_with_ipc(true).unwrap();
    pipe_close(ipc);
    let inherited = pipe_new_with_ipc(false).unwrap();
    let (mut reader, writer) = UnixStream::pair().unwrap();
    pipe_open(inherited, writer.into_raw_fd()).unwrap();

    let argv = [
        c"/bin/sh".to_owned(),
        c"-c".to_owned(),
        c"printf %s \"$W5_RAW\" >&3; printf inherited-fd4 >&4".to_owned(),
    ];
    let env = [c"W5_RAW=duplex-fd3".to_owned()];
    let exited = Rc::new(Cell::new(false));
    let exited_in_callback = exited.clone();
    let (process_id, pid) = process::spawn(
        SpawnOptions {
            argv: &argv,
            env: Some(&env),
            stdio: &[
                StdioSpec::Ignore,
                StdioSpec::InheritFd(1),
                StdioSpec::InheritFd(2),
                StdioSpec::Pipe(output),
                StdioSpec::Pipe(inherited),
            ],
            ..SpawnOptions::default()
        },
        move |status| {
            assert_eq!((status.code, status.signal), (0, 0));
            exited_in_callback.set(true);
        },
    )
    .unwrap();
    assert!(pid > 0);
    // The child inherited its own duplicate of fd 4.
    pipe_close(inherited);

    let received = Rc::new(RefCell::new(Vec::new()));
    let eof = Rc::new(Cell::new(false));
    let read = received.clone();
    let ended = eof.clone();
    pipe_read_start(output, move |result| match result.unwrap() {
        Some(chunk) => read.borrow_mut().extend_from_slice(chunk),
        None => {
            pipe_close(output);
            ended.set(true);
        }
    })
    .unwrap();
    loop_.run_until(|| eof.get() && exited.get());

    assert_eq!(&*received.borrow(), b"duplex-fd3");
    reader.set_nonblocking(true).unwrap();
    let mut bytes = [0; b"inherited-fd4".len()];
    reader.read_exact(&mut bytes).unwrap();
    assert_eq!(&bytes, b"inherited-fd4");

    assert!(!process::is_closing(process_id));
    process::close(process_id);
    assert!(process::is_closing(process_id));
}

fn main() {
    let root = std::env::args_os().nth(1).unwrap();
    let root = Path::new(&root);
    let fixture = Fixture::start();
    timers_and_work(&fixture);
    tcp(&fixture);
    #[cfg(unix)]
    {
        pipe(&fixture, root);
        signal(&fixture);
        process(&fixture);
        raw_spawn(&fixture);
    }
    fs_event(&fixture, root);
    fixture.finish();
    println!("Owned libuv handles, worker, TCP, pipe, process, and filesystem watcher passed");
}
