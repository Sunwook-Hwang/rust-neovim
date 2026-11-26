use super::ffi;
use super::handles::{self, HandleKind};
use crate::runtime_rs::uv::{
    error::{UvError, UvResult},
    process::{ExitStatus, ProcessId, SpawnOptions, StdioSpec},
};
use core::{
    cell::RefCell,
    ffi::{c_char, c_void},
    ptr,
};
use std::ffi::CStr;

type ExitCallback = Box<dyn FnOnce(ExitStatus)>;

thread_local! {
    static EXITS: RefCell<std::collections::HashMap<ProcessId, ExitCallback>> =
        RefCell::new(std::collections::HashMap::new());
}

#[repr(C)]
union StdioData {
    stream: *mut c_void,
    fd: i32,
}

#[repr(C)]
struct Stdio {
    flags: u32,
    data: StdioData,
}

#[repr(C)]
struct Options {
    exit: unsafe extern "C" fn(*mut c_void, i64, i32),
    file: *const c_char,
    args: *const *const c_char,
    env: *const *const c_char,
    cwd: *const c_char,
    flags: u32,
    stdio_count: i32,
    stdio: *mut Stdio,
    uid: crate::filesystem::operations::Owner,
    gid: crate::filesystem::operations::Owner,
}

const DETACHED: u32 = 1 << 3;
const HIDE: u32 = 1 << 4;
const INHERIT_FD: u32 = 0x02;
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

unsafe extern "C" fn exited(raw: *mut c_void, code: i64, signal: i32) {
    handles::callback_boundary(|| {
        // SAFETY: libuv supplied the live registered process handle for this exit.
        let Some(id) = (unsafe { handles::handle_id(raw) }).map(ProcessId) else {
            return;
        };
        let callback = EXITS.with(|exits| exits.borrow_mut().remove(&id));
        if let Some(callback) = callback {
            callback(ExitStatus { code, signal });
        }
    });
}

/// The command is executed directly. Pipes remain owned by their callers.
pub(crate) fn spawn(
    options: SpawnOptions<'_>,
    on_exit: impl FnOnce(ExitStatus) + 'static,
) -> UvResult<(ProcessId, i32)> {
    let file = options
        .argv
        .first()
        .ok_or_else(|| UvError::from_sys_error(22))?;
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
    let [stdin, stdout, stderr] = options.stdio;
    let mut streams = [stdio(stdin)?, stdio(stdout)?, stdio(stderr)?];
    let raw_options = Options {
        exit: exited,
        file: file.as_ptr(),
        args: args.as_ptr(),
        env: env.as_ref().map_or(ptr::null(), |env| env.as_ptr()),
        cwd: options.cwd.map_or(ptr::null(), CStr::as_ptr),
        flags: (u32::from(options.detach) * DETACHED) | (u32::from(options.hide) * HIDE),
        stdio_count: streams.len() as i32,
        stdio: streams.as_mut_ptr(),
        uid: 0,
        gid: 0,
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
    EXITS.with(|exits| exits.borrow_mut().insert(id, Box::new(on_exit)));
    handles::on_close(id.0, HandleKind::Process, move || {
        EXITS.with(|exits| exits.borrow_mut().remove(&id));
    })?;
    Ok((id, pid))
}

pub(crate) fn kill(id: ProcessId, signal: i32) -> UvResult<()> {
    let raw = handles::handle_ptr(id.0, HandleKind::Process)?;
    // SAFETY: the registry validated the kind and liveness of the process handle.
    UvError::from_status(unsafe { ffi::uv_process_kill(raw, signal) }).map(drop)
}

pub(crate) fn close(id: ProcessId) {
    handles::close_handle(id.0, HandleKind::Process);
}

pub(crate) fn is_closing(id: ProcessId) -> bool {
    handles::is_closing_handle(id.0, HandleKind::Process)
}
