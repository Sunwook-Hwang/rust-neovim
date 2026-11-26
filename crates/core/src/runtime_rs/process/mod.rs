//! Child-process transport on the editor loop.

#![allow(
    dead_code,
    unused_imports,
    reason = "Rust runtime APIs are shared with the Steel and LSP workstreams"
)]

mod system;

pub(crate) use system::{
    System, SystemCompleted, SystemInput, SystemOptions, SystemOutput, system,
};

use super::uv::{
    error::{UvError, UvResult},
    process::{self, ExitStatus, StdioSpec},
    stream::{self, PipeId},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::{CStr, CString, OsStr, OsString},
    path::PathBuf,
    rc::Rc,
};

pub(crate) use super::uv::process::ProcessId;

pub(crate) struct SpawnOptions {
    pub(crate) argv: Vec<OsString>,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) env: EnvMode,
    pub(crate) detached: bool,
}

pub(crate) enum EnvMode {
    Inherit,
    Merge(Vec<(String, String)>),
    Replace(Vec<(String, String)>),
}

pub(crate) type Output = Box<dyn FnMut(UvResult<Option<&[u8]>>)>;

pub(crate) struct ProcessCallbacks {
    pub(crate) stdout: Output,
    pub(crate) stderr: Output,
    pub(crate) exit: Box<dyn FnOnce(i64, i32)>,
}

struct Process {
    input: Option<PipeId>,
    output: [Option<PipeId>; 2],
    status: Option<ExitStatus>,
    open_outputs: usize,
    exit: Option<Box<dyn FnOnce(i64, i32)>>,
}

type State = Rc<RefCell<Process>>;

thread_local! {
    static LIVE: RefCell<HashMap<ProcessId, State>> = RefCell::new(HashMap::new());
}

fn os_string(value: &OsStr) -> UvResult<CString> {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        value.as_bytes()
    };
    #[cfg(not(unix))]
    let bytes = value.to_str().ok_or(UvError::INVALID)?.as_bytes();
    CString::new(bytes).map_err(|_| UvError::INVALID)
}

fn environment(mode: EnvMode) -> UvResult<Option<Vec<CString>>> {
    let (mut vars, additions) = match mode {
        EnvMode::Inherit => return Ok(None),
        EnvMode::Replace(additions) => (BTreeMap::new(), additions),
        EnvMode::Merge(additions) => {
            let mut vars: BTreeMap<_, _> = std::env::vars_os().collect();
            vars.remove(OsStr::new("NVIM_LISTEN_ADDRESS"));
            vars.insert("NVIM".into(), OsString::new());
            // SAFETY: spawn is a main-loop service. The editor owns the NUL-terminated server
            // address and the borrow ends before any callbacks or editor re-entry.
            unsafe {
                let address = crate::event::libuv_proc::retired::reovim_server_primary();
                if !address.is_null() && *address != 0 {
                    let address = CStr::from_ptr(address.cast());
                    #[cfg(unix)]
                    let address = {
                        use std::os::unix::ffi::OsStrExt;
                        OsStr::from_bytes(address.to_bytes()).to_owned()
                    };
                    #[cfg(not(unix))]
                    let address = OsString::from(address.to_string_lossy().as_ref());
                    vars.insert("NVIM".into(), address);
                }
            }
            (vars, additions)
        }
    };
    vars.extend(
        additions
            .into_iter()
            .map(|(key, value)| (key.into(), value.into())),
    );
    vars.into_iter()
        .map(|(mut key, value)| {
            key.push("=");
            key.push(value);
            os_string(&key)
        })
        .collect::<UvResult<Vec<_>>>()
        .map(Some)
}

fn pipes(enabled: [bool; 3]) -> UvResult<[Option<PipeId>; 3]> {
    let mut pipes = [None; 3];
    for (i, enabled) in enabled.into_iter().enumerate() {
        if enabled {
            match stream::pipe_new() {
                Ok(pipe) => pipes[i] = Some(pipe),
                Err(error) => {
                    for pipe in pipes.into_iter().flatten() {
                        stream::pipe_close(pipe);
                    }
                    return Err(error);
                }
            }
        }
    }
    Ok(pipes)
}

fn finish(id: ProcessId, state: &State) {
    let completion = {
        let mut state = state.borrow_mut();
        match state.status {
            Some(status) if state.open_outputs == 0 => state.exit.take().map(|exit| (status, exit)),
            _ => None,
        }
    };
    if let Some((status, exit)) = completion {
        LIVE.with(|live| live.borrow_mut().remove(&id));
        exit(status.code, status.signal);
    }
}

fn start_read(id: ProcessId, pipe: PipeId, state: State, mut output: Output) -> UvResult<()> {
    stream::pipe_read_start(pipe, move |result| {
        let finished = !matches!(result, Ok(Some(_)));
        if finished {
            stream::pipe_close(pipe);
            state.borrow_mut().open_outputs -= 1;
        }
        // The stream trampoline contains unwind. Keep EOF bookkeeping coherent if user code
        // panics before the process's exit event can be delivered.
        let delivered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| output(result)));
        if finished {
            finish(id, &state);
        }
        if let Err(panic) = delivered {
            std::panic::resume_unwind(panic);
        }
    })
}

pub(crate) fn spawn(
    options: SpawnOptions,
    callbacks: ProcessCallbacks,
) -> UvResult<(ProcessId, u32)> {
    spawn_pipes(
        options,
        true,
        [Some(callbacks.stdout), Some(callbacks.stderr)],
        callbacks.exit,
    )
}

fn spawn_pipes(
    options: SpawnOptions,
    input: bool,
    [stdout_handler, stderr_handler]: [Option<Output>; 2],
    exit: Box<dyn FnOnce(i64, i32)>,
) -> UvResult<(ProcessId, u32)> {
    super::uv::ensure_main_loop()?;
    let argv = options
        .argv
        .iter()
        .map(|arg| os_string(arg))
        .collect::<UvResult<Vec<_>>>()?;
    #[cfg(windows)]
    let argv = {
        let mut argv = argv;
        if let Some(file) = argv.first_mut() {
            let mut resolved = std::ptr::null_mut();
            // SAFETY: file is a live C string and the API writes an allocated path to resolved.
            if unsafe {
                crate::filesystem::reovim_os_can_exe(file.as_ptr().cast(), &mut resolved, true)
            } && !resolved.is_null()
            {
                // SAFETY: the lookup returned an allocated NUL-terminated path.
                unsafe {
                    *file = CStr::from_ptr(resolved.cast()).to_owned();
                    crate::allocation::xfree(resolved.cast());
                }
            }
        }
        argv
    };
    let cwd = options
        .cwd
        .as_ref()
        .map(|dir| os_string(dir.as_os_str()))
        .transpose()?;
    let env = environment(options.env)?;
    let [stdin, stdout, stderr] =
        pipes([input, stdout_handler.is_some(), stderr_handler.is_some()])?;
    let state = Rc::new(RefCell::new(Process {
        input: stdin,
        output: [stdout, stderr],
        status: None,
        open_outputs: usize::from(stdout.is_some()) + usize::from(stderr.is_some()),
        exit: Some(exit),
    }));
    let state_for_exit = Rc::clone(&state);
    let id_for_exit = Rc::new(std::cell::Cell::new(None));
    let exit_id = Rc::clone(&id_for_exit);
    let (id, pid) = process::spawn(
        process::SpawnOptions {
            argv: &argv,
            cwd: cwd.as_deref(),
            env: env.as_deref(),
            stdio: &[
                stdin.map_or(StdioSpec::Ignore, StdioSpec::ChildReads),
                stdout.map_or(StdioSpec::Ignore, StdioSpec::ChildWrites),
                stderr.map_or(StdioSpec::Ignore, StdioSpec::ChildWrites),
            ],
            detach: options.detached,
            hide: true,
            ..process::SpawnOptions::default()
        },
        move |status| {
            let Some(id) = exit_id.get() else { return };
            let input = {
                let mut state = state_for_exit.borrow_mut();
                state.status = Some(status);
                state.input.take()
            };
            if let Some(input) = input {
                stream::pipe_close(input);
            }
            process::close(id);
            finish(id, &state_for_exit);
        },
    )
    .inspect_err(|_| {
        for pipe in [stdin, stdout, stderr].into_iter().flatten() {
            stream::pipe_close(pipe);
        }
    })?;
    id_for_exit.set(Some(id));
    LIVE.with(|active| active.borrow_mut().insert(id, Rc::clone(&state)));
    for (pipe, handler) in [(stdout, stdout_handler), (stderr, stderr_handler)] {
        if let (Some(pipe), Some(handler)) = (pipe, handler)
            && let Err(error) = start_read(id, pipe, Rc::clone(&state), handler)
        {
            let _ = process_kill(id, 9);
            close_pipes(id);
            return Err(error);
        }
    }
    Ok((id, pid as u32))
}

fn close_pipes(id: ProcessId) {
    let state = LIVE.with(|live| live.borrow_mut().remove(&id));
    if let Some(state) = state {
        let (input, output, exit) = {
            let mut state = state.borrow_mut();
            (state.input.take(), state.output, state.exit.take())
        };
        drop(exit);
        for pipe in input.into_iter().chain(output.into_iter().flatten()) {
            stream::pipe_close(pipe);
        }
    }
}

fn input(id: ProcessId) -> UvResult<PipeId> {
    LIVE.with(|live| {
        live.borrow()
            .get(&id)
            .and_then(|state| state.borrow().input)
    })
    .ok_or(UvError::BROKEN_PIPE)
}

pub(crate) fn process_write(id: ProcessId, data: &[u8]) -> UvResult<()> {
    stream::pipe_write(input(id)?, data, None)
}

pub(crate) fn process_close_stdin(id: ProcessId) -> UvResult<()> {
    let pipe = input(id)?;
    stream::pipe_shutdown(pipe, move |_| stream::pipe_close(pipe))?;
    LIVE.with(|active| {
        if let Some(state) = active.borrow().get(&id) {
            state.borrow_mut().input.take();
        }
    });
    Ok(())
}

pub(crate) fn process_kill(id: ProcessId, signal: i32) -> UvResult<()> {
    if !LIVE.with(|active| active.borrow().contains_key(&id)) {
        return Err(UvError::INVALID);
    }
    process::kill(id, signal)
}

pub(crate) fn process_close(id: ProcessId) {
    close_pipes(id);
    // Keep libuv's child watcher until the exit callback reaps the process.
}

pub(crate) fn discard_processes() {
    let states = LIVE.with(|active| std::mem::take(&mut *active.borrow_mut()));
    for state in states.into_values() {
        let exit = state.borrow_mut().exit.take();
        drop(exit);
    }
}

#[cfg(feature = "steel")]
pub(crate) mod steel;
