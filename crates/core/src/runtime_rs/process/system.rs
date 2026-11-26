use super::{
    EnvMode, Output, ProcessId, SpawnOptions, process_close_stdin, process_kill, process_write,
    spawn_pipes,
};
use crate::runtime_rs::uv::{self, error::UvResult, timer::TimerId};
use std::{
    cell::RefCell,
    ffi::OsString,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) enum SystemInput {
    #[default]
    Disabled,
    Pipe,
    Bytes(Vec<u8>),
}

#[derive(Default)]
pub(crate) enum SystemOutput {
    #[default]
    Capture,
    Disabled,
    Callback(Output),
}

#[derive(Default)]
pub(crate) struct SystemOptions {
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) env: Option<Vec<(String, String)>>,
    pub(crate) clear_env: bool,
    pub(crate) stdin: SystemInput,
    pub(crate) stdout: SystemOutput,
    pub(crate) stderr: SystemOutput,
    pub(crate) text: bool,
    pub(crate) timeout_ms: Option<u64>,
    pub(crate) detached: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SystemCompleted {
    pub(crate) code: i64,
    pub(crate) signal: i32,
    pub(crate) stdout: Option<Vec<u8>>,
    pub(crate) stderr: Option<Vec<u8>>,
}

struct State {
    stdout: Option<Vec<u8>>,
    stderr: Option<Vec<u8>>,
    timeout: bool,
    timer: Option<TimerId>,
    result: Option<SystemCompleted>,
}

#[derive(Clone)]
pub(crate) struct System {
    id: ProcessId,
    pub(crate) pid: u32,
    pub(crate) has_stdin: bool,
    timeout_ms: Option<u64>,
    state: Rc<RefCell<State>>,
}

impl System {
    pub(crate) fn kill(&self, signal: i32) -> UvResult<()> {
        process_kill(self.id, signal)
    }

    pub(crate) fn write(&self, bytes: Option<&[u8]>) -> UvResult<()> {
        match bytes {
            Some(bytes) => process_write(self.id, bytes),
            None => process_close_stdin(self.id),
        }
    }

    pub(crate) fn is_closing(&self) -> bool {
        uv::process::is_closing(self.id)
    }

    pub(crate) fn wait(&self, timeout_ms: Option<u64>) -> UvResult<Option<SystemCompleted>> {
        let timeout = timeout_ms.or(self.timeout_ms).map(Duration::from_millis);
        if let Some(result) = self.wait_for(timeout)? {
            return Ok(Some(result));
        }
        self.state.borrow_mut().timeout = true;
        let _ = self.kill(9);
        self.wait_for(timeout)
    }

    fn wait_for(&self, timeout: Option<Duration>) -> UvResult<Option<SystemCompleted>> {
        let start = Instant::now();
        loop {
            if let Some(result) = self.state.borrow().result.clone() {
                return Ok(Some(result));
            }
            let poll = match timeout {
                Some(timeout) => {
                    let elapsed = start.elapsed();
                    if elapsed >= timeout {
                        return Ok(None);
                    }
                    (timeout - elapsed).as_millis().clamp(1, i64::MAX as u128) as i64
                }
                None => -1,
            };
            if !uv::poll_main(poll)? {
                return Ok(None);
            }
        }
    }
}

fn collector(
    output: SystemOutput,
    text: bool,
    state: &Rc<RefCell<State>>,
    slot: fn(&mut State) -> &mut Option<Vec<u8>>,
) -> Option<Output> {
    match output {
        SystemOutput::Disabled => None,
        SystemOutput::Callback(callback) => Some(callback),
        SystemOutput::Capture => {
            *slot(&mut state.borrow_mut()) = Some(Vec::new());
            let state = Rc::clone(state);
            Some(Box::new(move |result| {
                let Ok(Some(mut bytes)) = result else { return };
                let mut state = state.borrow_mut();
                if let Some(output) = slot(&mut state) {
                    if text {
                        while let Some(i) = bytes.windows(2).position(|pair| pair == b"\r\n") {
                            output.extend_from_slice(&bytes[..i]);
                            output.push(b'\n');
                            bytes = &bytes[i + 2..];
                        }
                    }
                    output.extend_from_slice(bytes);
                }
            }))
        }
    }
}

pub(crate) fn system(
    argv: Vec<OsString>,
    options: SystemOptions,
    on_exit: Option<Box<dyn FnOnce(SystemCompleted)>>,
) -> UvResult<System> {
    let state = Rc::new(RefCell::new(State {
        stdout: None,
        stderr: None,
        timeout: false,
        timer: None,
        result: None,
    }));
    let stdout = collector(options.stdout, options.text, &state, |state| {
        &mut state.stdout
    });
    let stderr = collector(options.stderr, options.text, &state, |state| {
        &mut state.stderr
    });
    let env = match (options.clear_env, options.env) {
        (false, env) => EnvMode::Merge(env.unwrap_or_default()),
        (true, None) => EnvMode::Inherit,
        (true, Some(env)) => EnvMode::Replace(env),
    };

    let completed = Rc::clone(&state);
    let has_stdin = !matches!(options.stdin, SystemInput::Disabled);
    let (id, pid) = spawn_pipes(
        SpawnOptions {
            argv,
            cwd: options.cwd,
            env,
            detached: options.detached,
        },
        has_stdin,
        [stdout, stderr],
        Box::new(move |mut code, signal| {
            let (timer, result) = {
                let mut state = completed.borrow_mut();
                if (code == 0 || code == 1) && state.timeout {
                    code = 124;
                }
                let result = SystemCompleted {
                    code,
                    signal,
                    stdout: state.stdout.take(),
                    stderr: state.stderr.take(),
                };
                state.result = Some(result.clone());
                (state.timer.take(), result)
            };
            if let Some(timer) = timer {
                uv::timer::timer_close(timer);
            }
            if let Some(on_exit) = on_exit {
                on_exit(result);
            }
        }),
    )?;
    let system = System {
        id,
        pid,
        has_stdin,
        timeout_ms: options.timeout_ms,
        state,
    };
    let setup = (|| {
        if let SystemInput::Bytes(bytes) = options.stdin {
            system.write(Some(&bytes))?;
            system.write(None)?;
        }
        if let Some(timeout_ms) = options.timeout_ms {
            let target = system.clone();
            let timer = uv::timer_once(timeout_ms, move || {
                if !target.is_closing() {
                    target.state.borrow_mut().timeout = true;
                    let _ = target.kill(15);
                }
            })?;
            system.state.borrow_mut().timer = Some(timer);
        }
        Ok(())
    })();
    if let Err(error) = setup {
        let _ = system.kill(9);
        super::close_pipes(id);
        return Err(error);
    }
    Ok(system)
}
