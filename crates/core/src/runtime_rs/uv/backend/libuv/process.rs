use super::ffi;
use super::handles::{self, HandleKind};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    process::{ExitStatus, ProcessId, SpawnOptions, StdioSpec},
};
use core::{
    cell::RefCell,
    ffi::{c_char, c_void},
    mem::MaybeUninit,
    ptr,
};
use std::ffi::CStr;

type ExitCallback = Box<dyn FnOnce(ExitStatus)>;

struct LiveProcess {
    on_exit: ExitCallback,
    detached: bool,
    signaled: bool,
}

thread_local! {
    static EXITS: RefCell<std::collections::HashMap<ProcessId, LiveProcess>> =
        RefCell::new(std::collections::HashMap::new());
}

#[repr(C)]
pub(super) union StdioData {
    pub(super) stream: *mut c_void,
    pub(super) fd: i32,
}

#[repr(C)]
pub(crate) struct Stdio {
    pub(super) flags: u32,
    pub(super) data: StdioData,
}

#[repr(C)]
pub(crate) struct Options<Exit = unsafe extern "C" fn(*mut c_void, i64, i32)> {
    pub(crate) exit: Exit,
    pub(crate) file: *const c_char,
    pub(crate) args: *const *const c_char,
    pub(crate) env: *const *const c_char,
    pub(crate) cwd: *const c_char,
    pub(crate) flags: u32,
    pub(crate) stdio_count: i32,
    pub(crate) stdio: *mut Stdio,
    pub(crate) uid: crate::filesystem::operations::Owner,
    pub(crate) gid: crate::filesystem::operations::Owner,
}

const SET_UID: u32 = 1;
const SET_GID: u32 = 1 << 1;
const VERBATIM: u32 = 1 << 2;
const DETACHED: u32 = 1 << 3;
const HIDE: u32 = 1 << 4;
const INHERIT_FD: u32 = 0x02;
const INHERIT_STREAM: u32 = 0x04;
const CREATE_PIPE: u32 = 0x01;
const READABLE_PIPE: u32 = 0x10;
const WRITABLE_PIPE: u32 = 0x20;

fn stdio(spec: StdioSpec) -> UvResult<Stdio> {
    Ok(match spec {
        StdioSpec::Ignore => Stdio {
            flags: 0,
            data: StdioData {
                stream: ptr::null_mut(),
            },
        },
        StdioSpec::InheritFd(fd) => Stdio {
            flags: INHERIT_FD,
            data: StdioData { fd },
        },
        StdioSpec::Pipe(pipe) => {
            let stream = handles::handle_ptr(pipe.0, HandleKind::Pipe)?;
            let flags = if stream_has_fd(stream) {
                INHERIT_STREAM
            } else {
                CREATE_PIPE | READABLE_PIPE | WRITABLE_PIPE
            };
            Stdio {
                flags,
                data: StdioData { stream },
            }
        }
        StdioSpec::Tcp(tcp) => {
            let stream = handles::handle_ptr(tcp.0, HandleKind::Tcp)?;
            if !stream_has_fd(stream) {
                return Err(UvError::INVALID);
            }
            Stdio {
                flags: INHERIT_STREAM,
                data: StdioData { stream },
            }
        }
        StdioSpec::ChildReads(pipe) | StdioSpec::ChildWrites(pipe) => {
            let direction = match spec {
                StdioSpec::ChildReads(_) => READABLE_PIPE,
                _ => WRITABLE_PIPE,
            };
            Stdio {
                flags: CREATE_PIPE | direction,
                data: StdioData {
                    stream: handles::handle_ptr(pipe.0, HandleKind::Pipe)?,
                },
            }
        }
    })
}

fn stream_has_fd(stream: *const c_void) -> bool {
    let mut fd = MaybeUninit::<isize>::uninit();
    // SAFETY: called with a valid typed stream. An isize-sized slot fits uv_os_fd_t
    // (a Windows HANDLE or Unix int), and only the status is inspected.
    (unsafe { ffi::uv_fileno(stream, fd.as_mut_ptr().cast()) }) == 0
}

unsafe extern "C" fn exited(raw: *mut c_void, code: i64, signal: i32) {
    handles::fast_callback_boundary(|| {
        // SAFETY: libuv supplied the live registered process handle for this exit.
        let Some(id) = (unsafe { handles::handle_id(raw) }).map(ProcessId) else {
            return;
        };
        let callback = EXITS.with(|exits| exits.borrow_mut().remove(&id));
        if let Some(live) = callback {
            (live.on_exit)(ExitStatus { code, signal });
        }
    });
}

/// The command is executed directly. Pipes remain owned by their callers.
pub(crate) fn spawn(
    options: SpawnOptions<'_>,
    on_exit: impl FnOnce(ExitStatus) + 'static,
) -> UvResult<(ProcessId, i32)> {
    let file = options.argv.first().ok_or(UvError::INVALID)?;
    let args: Vec<_> = options
        .argv
        .iter()
        .map(|arg| arg.as_ptr())
        .chain([ptr::null()])
        .collect();
    let env: Option<Vec<_>> = options.env.map(|entries| {
        entries
            .iter()
            .map(|entry| entry.as_ptr())
            .chain([ptr::null()])
            .collect()
    });
    let mut streams = options
        .stdio
        .iter()
        .copied()
        .map(stdio)
        .collect::<UvResult<Vec<_>>>()?;
    let count = i32::try_from(streams.len()).map_err(|_| UvError::INVALID)?;
    let flags = [
        (options.uid.is_some(), SET_UID),
        (options.gid.is_some(), SET_GID),
        (options.verbatim, VERBATIM),
        (options.detach, DETACHED),
        (options.hide, HIDE),
    ]
    .into_iter()
    .filter_map(|(set, flag)| set.then_some(flag))
    .fold(0, core::ops::BitOr::bitor);
    let raw_options: Options = Options {
        exit: exited,
        file: file.as_ptr(),
        args: args.as_ptr(),
        env: env.as_ref().map_or(ptr::null(), |env| env.as_ptr()),
        cwd: options.cwd.map_or(ptr::null(), CStr::as_ptr),
        flags,
        stdio_count: count,
        stdio: if streams.is_empty() {
            ptr::null_mut()
        } else {
            streams.as_mut_ptr()
        },
        uid: options.uid.unwrap_or_default(),
        gid: options.gid.unwrap_or_default(),
    };
    let id = ProcessId(handles::register_handle(
        HandleKind::Process,
        |loop_, raw| {
            // SAFETY: the registry provides the stable process slot and live loop, and all options
            // and initialized pipes outlive this synchronous spawn call.
            unsafe { ffi::uv_spawn(loop_, raw, (&raw const raw_options).cast()) }
        },
    )?);
    let raw = handles::handle_ptr(id.0, HandleKind::Process)?;
    // SAFETY: successful spawn initialized this process slot. The callback can run only after
    // returning to the loop.
    let pid = unsafe { ffi::uv_process_get_pid(raw) };
    let detached = options.detach;
    EXITS.with(|exits| {
        exits.borrow_mut().insert(
            id,
            LiveProcess {
                on_exit: Box::new(on_exit),
                detached,
                signaled: false,
            },
        )
    });
    handles::on_close(id.0, HandleKind::Process, move || {
        EXITS.with(|exits| exits.borrow_mut().remove(&id));
    })?;
    Ok((id, pid))
}

pub(crate) fn kill(id: ProcessId, signal: i32) -> UvResult<()> {
    let raw = handles::handle_ptr(id.0, HandleKind::Process)?;
    // SAFETY: the registry validated the kind and liveness of the process handle.
    let res = UvError::from_status(unsafe { ffi::uv_process_kill(raw, signal) }).map(drop);
    if res.is_ok() && signal != 0 {
        EXITS.with(|exits| {
            if let Some(live) = exits.borrow_mut().get_mut(&id) {
                live.signaled = true;
            }
        });
    }
    res
}

pub(crate) fn close(id: ProcessId) {
    handles::close_handle(id.0, HandleKind::Process);
}

pub(crate) fn is_closing(id: ProcessId) -> bool {
    handles::is_closing_handle(id.0, HandleKind::Process)
}

/// Live processes that must be reaped before exit: all non-detached children plus any
/// detached child (such as an LSP server) that was already signaled to terminate.
fn live_to_reap() -> Vec<(ProcessId, bool)> {
    EXITS.with(|exits| {
        exits
            .borrow()
            .iter()
            .filter_map(|(&id, live)| {
                (!live.detached || live.signaled).then_some((id, live.signaled))
            })
            .collect()
    })
}

/// Terminate and reap live non-detached (and already-signaled detached) `runtime_rs::uv` child
/// processes during `reovim_event_teardown` so grandchildren (e.g. LSP servers) never outlive
/// the editor.
pub(crate) fn teardown(main_loop: *mut c_void) {
    crate::runtime_rs::lsp::state::terminate_remaining();
    let mut ids = live_to_reap();
    if ids.is_empty() {
        return;
    }
    for &(id, already_signaled) in &ids {
        if !already_signaled {
            let _ = kill(id, 15);
        }
    }
    // SAFETY: `reovim_event_teardown` runs on the main editor thread with the live event host.
    let host = unsafe { crate::event::runtime::native_host() };
    let poll_until_reaped = |budget: std::time::Duration| -> Vec<(ProcessId, bool)> {
        let start = std::time::Instant::now();
        loop {
            // SAFETY: `main_loop` is the live editor loop during `reovim_event_teardown`.
            unsafe {
                crate::event::loop_state::reovim_event_loop_loop_poll_events(main_loop, 10, host);
            }
            crate::runtime_rs::lsp::state::terminate_remaining();
            let remaining = live_to_reap();
            if remaining.is_empty() || start.elapsed() >= budget {
                return remaining;
            }
        }
    };
    ids = poll_until_reaped(std::time::Duration::from_millis(1000));
    if !ids.is_empty() {
        for &(id, _) in &ids {
            let _ = kill(id, 9);
        }
        let _ = poll_until_reaped(std::time::Duration::from_millis(500));
    }
}
