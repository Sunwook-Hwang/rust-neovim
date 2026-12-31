//! The child processes of the editor: start, wait and stop, and the order of what follows an exit.
//!
//! A process is an entry of one table, and its owner (a channel, a shell command) holds the id of it until it calls
//! `forget`. What is still to come from libuv or the system holds the entry itself. So what is asked of an id later
//! finds nothing, and nothing is ever told to an owner that is gone.
use super::{
    loop_state::{self, MainLoop, main_loop},
    multiqueue::{Queue, put_or_run},
    stream::{self, StreamId},
};
use crate::runtime_rs::uv::legacy::{self, ChildIo, Command, ProcessHandle};
use crate::upcalls_features::{
    reovim_upcall_feat_os_proc_tree_kill as tree_kill, reovim_upcall_feat_pty_spawn as pty_spawn,
};
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
    num::{NonZeroI32, NonZeroU64},
};
use std::{
    collections::BTreeMap,
    ffi::CString,
    os::fd::{AsRawFd, IntoRawFd, OwnedFd},
    rc::Rc,
};

const TERM_SIGNAL: i32 = 15;
const HUP_SIGNAL: i32 = 1;
const KILL_SIGNAL: i32 = 9;
const WINDOWS: bool = cfg!(windows);

/// The name of a process. Its owners are records that start as zeroed bytes, and those are `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct ProcId(NonZeroU64);

/// The number of a child that was started and not reaped yet, the only thing that a signal is sent to.
///
/// 0 names the group of the editor, 1 is init, and -1 every process of the user, so none of them is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct ChildPid(NonZeroI32);

impl ChildPid {
    /// The number that the system gave a new child.
    pub fn of_spawn(pid: i32) -> Option<Self> {
        NonZeroI32::new(pid).filter(|pid| pid.get() > 1).map(Self)
    }

    pub fn get(self) -> i32 {
        self.0.get()
    }
}

/// The terminal that a process runs in.
pub trait Pty {
    fn resize(&self, width: u16, height: u16);
    /// Continues a suspended child.
    fn resume(&self, child: ChildPid);
    /// Moves what the system still holds to the end that the editor reads.
    fn flush_master(&self);
    fn close_master(&self);
    fn tty_name(&self) -> Option<CString>;
    /// Gives everything back. `closed` runs when that is done.
    fn close(&self, closed: Box<dyn FnOnce()>);
}

/// What a process in a terminal of its own is started from.
pub struct PtyStart<'a> {
    pub id: ProcId,
    pub argv: &'a [CString],
    pub exepath: Option<&'a CStr>,
    pub cwd: Option<&'a CStr>,
    pub env: Option<&'a [CString]>,
    pub width: u16,
    pub height: u16,
    pub input: Option<StreamId>,
    pub out: Option<StreamId>,
}

pub type StartedPty = (Box<dyn Pty>, ChildPid);

enum Backend {
    Uv(ProcessHandle),
    Pty(Box<dyn Pty>),
}

/// Runs with the status of a process that ended.
pub type OnExit = Box<dyn FnOnce(i32)>;

/// What a process is started from.
#[derive(Default)]
pub struct Start {
    pub argv: Vec<CString>,
    /// The program, where that is not the first word.
    pub exepath: Option<CString>,
    pub cwd: Option<CString>,
    /// The environment as `NAME=value`. Without one a process has that of the editor, and a terminal an empty one.
    pub env: Option<Vec<CString>>,
    pub events: Option<Queue>,
    /// Width and height of the terminal that it runs in.
    pub pty: Option<(u16, u16)>,
    pub input: bool,
    pub out: bool,
    pub err: bool,
    pub forward_err: bool,
    pub detach: bool,
    pub overlapped: bool,
    pub noinherit: bool,
    /// Runs once with the status, when the process ended and its streams are closed.
    pub on_exit: Option<OnExit>,
    /// Runs when the process is suspended (true) or goes on.
    pub on_state: Option<Box<dyn Fn(bool)>>,
}

struct Process {
    id: ProcId,
    backend: Backend,
    argv: Rc<[CString]>,
    events: Option<Queue>,
    detach: bool,
    /// The number that it had, for who asks.
    pid: i32,
    /// The number while it can be signalled. It goes when the child is reaped, for the system may give it away.
    child: Cell<Option<ChildPid>>,
    status: Cell<i32>,
    /// The handles that are not closed, and the `wait` that runs.
    open: Cell<i32>,
    exit_signal: Cell<u8>,
    stopped_time: Cell<u64>,
    closed: Cell<bool>,
    input: Option<StreamId>,
    out: Option<StreamId>,
    err: Option<StreamId>,
    on_exit: Cell<Option<OnExit>>,
    on_state: Option<Box<dyn Fn(bool)>>,
}

thread_local! {
    static PROCESSES: RefCell<BTreeMap<ProcId, Rc<Process>>> = const { RefCell::new(BTreeMap::new()) };
    static LAST: Cell<u64> = const { Cell::new(0) };
    /// The running child processes, in the order of their start, until the last handle of each is closed.
    static CHILDREN: RefCell<Vec<Rc<Process>>> = const { RefCell::new(Vec::new()) };
    static TEARING_DOWN: Cell<bool> = const { Cell::new(false) };
    /// The processes whose last output is being read, which an exit of the editor waits for.
    static EXIT_DELAY: Cell<i32> = const { Cell::new(0) };
    /// The status that an exit during that waits with.
    static DELAYED_EXIT_STATUS: Cell<i32> = const { Cell::new(0) };
}

/// The child process at `index` of the running ones.
pub fn child_at(index: usize) -> Option<ProcId> {
    CHILDREN.with_borrow(|children| children.get(index).map(|child| child.id))
}

fn get(process: Option<ProcId>) -> Option<Rc<Process>> {
    PROCESSES.with_borrow(|processes| processes.get(&process?).cloned())
}

fn next_id() -> ProcId {
    let id = LAST.get() + 1;
    LAST.set(id);
    ProcId(NonZeroU64::new(id).expect("a count from 1"))
}

fn advance_wait_remaining(remaining: i64, before_ns: u64, now_ns: u64) -> Option<i64> {
    if remaining == 0 {
        return None;
    }
    if remaining < 0 {
        return Some(remaining);
    }
    let elapsed_ms = (now_ns.wrapping_sub(before_ns) / 1_000_000) as i64;
    let next = remaining.wrapping_sub(elapsed_ms);
    (next > 0).then_some(next)
}

fn should_ignore_closed_during_teardown(
    tearing_down: bool,
    closed: bool,
    detach: bool,
    is_pty: bool,
) -> bool {
    tearing_down && closed && (detach || is_pty)
}

fn should_skip_stop(status: i32, stopped_time: u64) -> bool {
    status >= 0 || stopped_time != 0
}

fn hrtime_if_positive(remaining: i64) -> u64 {
    if remaining > 0 {
        reovim_base::uv_native::os::uv_hrtime()
    } else {
        0
    }
}

fn process(loop_: MainLoop, queue: Option<Queue>, ms: i64) {
    if loop_state::run_waiting(queue) {
        return;
    }
    loop_state::poll_live(loop_, ms);
}
fn until(loop_: MainLoop, queue: Option<Queue>, ms: i64, mut done: impl FnMut() -> bool) {
    let mut remaining = ms;
    let mut before = hrtime_if_positive(remaining);
    while !done() {
        process(loop_, queue, remaining);
        let now = hrtime_if_positive(remaining);
        let Some(next) = advance_wait_remaining(remaining, before, now) else {
            break;
        };
        if next != remaining {
            before = before.wrapping_add(((remaining - next) as u64) * 1_000_000);
        }
        remaining = next;
    }
}

fn compute_exit_status(status: i64, signal: i32, win_exit_signal: u8, windows: bool) -> i32 {
    let effective_signal = if windows {
        i32::from(win_exit_signal)
    } else {
        signal
    };
    if effective_signal != 0 {
        128i32.wrapping_add(effective_signal)
    } else {
        status as i32
    }
}

fn start_timer() {
    if let Some(ev_loop) = main_loop() {
        ev_loop.start_children_kill_timer();
    }
}

impl Process {
    fn is_pty(&self) -> bool {
        matches!(self.backend, Backend::Pty(_))
    }

    fn close_streams(&self) {
        for stream in [self.input, self.out, self.err] {
            stream::may_close(stream);
        }
    }

    fn signal(&self, signal: i32) {
        self.exit_signal.set(signal as u8);
        if let Some(child) = self.child.get() {
            tree_kill(child, signal);
        }
    }

    /// One handle of the process is closed. After the last its owner is told, from its own events.
    fn handle_closed(self: &Rc<Self>) {
        self.open.set(self.open.get().wrapping_sub(1));
        if self.open.get() != 0 {
            return;
        }
        CHILDREN.with_borrow_mut(|children| children.retain(|child| child.id != self.id));
        let process = self.clone();
        put_or_run(self.events, move || {
            if let Some(told) = process.on_exit.take() {
                told(process.status.get());
            }
        });
    }

    fn close(self: &Rc<Self>) {
        let closed = self.closed.get();
        if should_ignore_closed_during_teardown(
            TEARING_DOWN.get(),
            closed,
            self.detach,
            self.is_pty(),
        ) {
            return;
        }
        assert!(!closed);
        self.closed.set(true);
        let process = self.clone();
        match &self.backend {
            Backend::Uv(handle) => {
                if self.detach {
                    handle.unref();
                }
                handle.close(move || process.handle_closed());
            }
            Backend::Pty(pty) => pty.close(Box::new(move || process.handle_closed())),
        }
    }

    fn stop(&self) {
        if should_skip_stop(self.status.get(), self.stopped_time.get()) {
            return;
        }
        self.stopped_time
            .set(reovim_base::uv_native::os::uv_hrtime());
        match &self.backend {
            Backend::Uv(_) => self.signal(TERM_SIGNAL),
            Backend::Pty(pty) => {
                self.exit_signal.set(HUP_SIGNAL as u8);
                self.close_streams();
                pty.close_master();
            }
        }
        start_timer();
    }

    /// The child ended, with a status where that is known. Its last output is read from its events.
    fn ended(self: &Rc<Self>, status: Option<i32>) {
        self.child.set(None);
        if let Some(status) = status {
            self.status.set(status);
        }
        let process = self.clone();
        let events = self.events.or_else(loop_state::main_events);
        put_or_run(events, move || process.close_handles());
    }

    /// Reads what a process that ended has left in `stream`.
    fn flush(&self, stream_id: Option<StreamId>) {
        let Some(id) = stream_id else {
            return;
        };
        id.begin_exit_flush();
        let Some(stream) = id.get() else {
            return;
        };
        if stream.closed.get() {
            return;
        }
        let mut maximum = usize::MAX;
        if WINDOWS || !self.is_pty() || TEARING_DOWN.get() {
            let size = stream
                .handle
                .receive_buffer_size()
                .map_or(legacy::BLOCK_SIZE, |size| size as usize);
            maximum = stream.read_count().wrapping_add(size);
        }
        while !stream.closed.get() && stream.read_count() < maximum {
            let before = stream.read_count();
            if let Backend::Pty(pty) = &self.backend
                && !stream.did_eof()
            {
                pty.flush_master();
            }
            if let Some(ev_loop) = main_loop() {
                loop_state::poll_live(ev_loop, 0);
            }
            if before == stream.read_count() {
                stream.tell_end();
                break;
            }
        }
    }

    /// Reads the last output of a process that ended and closes its streams.
    fn close_handles(self: &Rc<Self>) {
        EXIT_DELAY.set(EXIT_DELAY.get() + 1);
        self.flush(self.out);
        self.flush(self.err);
        self.close_streams();
        self.close();
        EXIT_DELAY.set(EXIT_DELAY.get() - 1);
    }

    fn wait(self: &Rc<Self>, ms: i32, events: Option<Queue>) -> i32 {
        let Some(ev_loop) = main_loop() else {
            return -1;
        };
        if self.open.get() == 0 {
            let status = self.status.get();
            process(ev_loop, self.events, 0);
            return status;
        }
        let events = events.or(self.events);
        self.open.set(self.open.get().wrapping_add(1));
        until(ev_loop, events, i64::from(ms), || {
            reovim_base::editor_globals::got_int() || self.open.get() == 1
        });
        if reovim_base::editor_globals::got_int() {
            reovim_base::editor_globals::set_got_int(false);
            self.stop();
            if ms == -1 {
                until(ev_loop, events, -1, || self.open.get() == 1);
            } else {
                process(ev_loop, events, 0);
            }
            self.status.set(-2);
        }
        if self.open.get() == 1 {
            self.handle_closed();
            loop_state::run_waiting(self.events);
        } else {
            self.open.set(self.open.get().wrapping_sub(1));
        }
        self.status.get()
    }
}

pub(crate) fn handle_process_kill_timer() {
    // The callbacks of the children run later, from their events.
    CHILDREN.with_borrow(|children| {
        for child in children {
            let time = child.stopped_time.get();
            if child.status.get() >= 0 || time == 0 {
                continue;
            }
            if !child.is_pty() || time == u64::MAX {
                child.signal(KILL_SIGNAL);
            } else {
                child.signal(TERM_SIGNAL);
                child.stopped_time.set(u64::MAX);
                start_timer();
            }
        }
    });
}

/// Makes the end of `parent` that a new process gets. On Windows libuv can `create` the pipe, and nothing of the
/// editor is inherited then. Otherwise the end waits in `closing`, which is dropped when the process runs.
fn child_end(
    parent: StreamId,
    readable: bool,
    create: bool,
    overlapped: bool,
    closing: &mut Vec<OwnedFd>,
) -> ChildIo {
    const CREATE_PIPE: u32 = 1;
    const READABLE: u32 = 16;
    const WRITABLE: u32 = 32;
    const OVERLAPPED_PIPE: u32 = 64;
    const NONBLOCK: i32 = 64;
    if WINDOWS && create {
        let mut flags = CREATE_PIPE | if readable { READABLE } else { WRITABLE };
        if overlapped {
            flags |= OVERLAPPED_PIPE | READABLE;
        }
        return ChildIo::Piped(parent, flags);
    }
    let child_flags = if WINDOWS && overlapped { NONBLOCK } else { 0 };
    let ends = if readable {
        legacy::pipe_owned(child_flags, NONBLOCK).map(|[read, write]| (read, write))
    } else {
        legacy::pipe_owned(NONBLOCK, 0).map(|[read, write]| (write, read))
    };
    let Ok((child, ours)) = ends else {
        return ChildIo::Inherited(-1);
    };
    parent.open(ours.into_raw_fd());
    let end = ChildIo::Inherited(child.as_raw_fd());
    closing.push(child);
    end
}

fn spawn_uv(id: ProcId, start: &Start, pipes: [Option<StreamId>; 3]) -> Result<Started, i32> {
    const DETACHED: u32 = 8;
    const HIDE: u32 = 16;
    let Some(program) = start.exepath.as_ref().or(start.argv.first()) else {
        return Err(legacy::INVALID_STATUS);
    };
    let mut closing = Vec::new();
    let mut stdio = vec![ChildIo::Ignored; 3];
    for (at, pipe) in pipes.into_iter().enumerate() {
        if let Some(parent) = pipe {
            let create = at == 1 || start.noinherit;
            stdio[at] = child_end(parent, at == 0, create, start.overlapped, &mut closing);
        } else if at == 2 && start.forward_err {
            stdio[at] = ChildIo::Inherited(2);
        }
    }
    if reovim_base::editor_globals::ui_client_forward_stdin() {
        stdio.push(ChildIo::Inherited(0));
    }
    let detached = !WINDOWS || start.detach;
    let command = Command {
        file: program,
        args: &start.argv,
        env: start.env.as_deref(),
        cwd: start.cwd.as_deref(),
        flags: HIDE | if detached { DETACHED } else { 0 },
        stdio: &stdio,
    };
    let exited = move |status, signal| {
        if let Some(process) = get(Some(id)) {
            let by = process.exit_signal.get();
            process.ended(Some(compute_exit_status(status, signal, by, WINDOWS)));
        }
    };
    let (handle, pid) = ProcessHandle::spawn(&command, exited).map_err(|error| error.0)?;
    Ok((Backend::Uv(handle), pid, ChildPid::of_spawn(pid)))
}

type Started = (Backend, i32, Option<ChildPid>);

fn spawn_pty(
    id: ProcId,
    start: &Start,
    (width, height): (u16, u16),
    pipes: [Option<StreamId>; 3],
) -> Result<Started, i32> {
    let (pty, child) = pty_spawn(&PtyStart {
        id,
        argv: &start.argv,
        exepath: start.exepath.as_deref(),
        cwd: start.cwd.as_deref(),
        env: start.env.as_deref(),
        width,
        height,
        input: pipes[0],
        out: pipes[1],
    })?;
    Ok((Backend::Pty(pty), child.get(), Some(child)))
}

/// The pipes of a new process. A stream that it does not have is none, and none counts as closed.
fn make_pipes(wanted: [bool; 3]) -> Result<[Option<StreamId>; 3], i32> {
    let mut pipes = [None; 3];
    let mut status = 0;
    for (slot, wanted) in pipes.iter_mut().zip(wanted) {
        match wanted.then(StreamId::pipe).transpose() {
            Ok(pipe) => *slot = pipe,
            Err(error) => status = status.min(error.0),
        }
    }
    if status != 0 {
        discard(pipes);
        return Err(status);
    }
    Ok(pipes)
}

/// Closes the streams of a process that did not start.
fn discard(pipes: [Option<StreamId>; 3]) {
    pipes.into_iter().flatten().for_each(StreamId::discard);
}

impl ProcId {
    /// The id as a record of bytes holds it, where 0 is no process.
    pub fn to_bits(self) -> u64 {
        self.0.get()
    }

    pub fn from_bits(bits: u64) -> Option<Self> {
        NonZeroU64::new(bits).map(Self)
    }

    /// Starts a process, whose entry stays until `forget`. The error is a status of libuv.
    pub fn spawn(start: Start) -> Result<Self, i32> {
        assert!(!(start.err && start.forward_err));
        if main_loop().is_none() {
            return Err(-1);
        }
        let pipes = make_pipes([start.input, start.out, start.err])?;
        let id = next_id();
        let started = match start.pty {
            Some(size) => spawn_pty(id, &start, size, pipes),
            None => spawn_uv(id, &start, pipes),
        };
        let (backend, pid, child) = started.inspect_err(|_| discard(pipes))?;
        let process = Rc::new(Process {
            id,
            backend,
            argv: start.argv.into(),
            events: start.events,
            detach: start.detach,
            pid,
            child: Cell::new(child),
            status: Cell::new(-1),
            open: Cell::new(1),
            exit_signal: Cell::new(0),
            stopped_time: Cell::new(0),
            closed: Cell::new(false),
            input: pipes[0],
            out: pipes[1],
            err: pipes[2],
            on_exit: Cell::new(start.on_exit),
            on_state: start.on_state,
        });
        for stream in pipes.into_iter().flatten() {
            let owner = process.clone();
            stream.on_closed(move || owner.handle_closed());
            process.open.set(process.open.get() + 1);
        }
        PROCESSES.with_borrow_mut(|processes| processes.insert(id, process.clone()));
        CHILDREN.with_borrow_mut(|children| children.push(process));
        Ok(id)
    }

    /// The child, until it is reaped.
    pub fn child(self) -> Option<ChildPid> {
        get(Some(self))?.child.get()
    }

    /// The system reports the end of the child, with its status where it has one.
    pub fn ended(self, status: Option<i32>) {
        if let Some(process) = get(Some(self)) {
            process.ended(status);
        }
    }

    /// The system reports that the child is suspended or goes on.
    pub fn suspended(self, suspended: bool) {
        if let Some(process) = get(Some(self))
            && let Some(told) = &process.on_state
        {
            told(suspended);
        }
    }

    /// The signal that the editor ended the process with, or 0.
    pub fn exit_signal(self) -> i32 {
        get(Some(self)).map_or(0, |process| i32::from(process.exit_signal.get()))
    }

    /// One handle of the process is closed, for a stream whose `on_closed` was replaced.
    pub fn handle_closed(self) {
        if let Some(process) = get(Some(self)) {
            process.handle_closed();
        }
    }
}

/// The owner needs the process no more.
pub fn forget(process: Option<ProcId>) {
    let process = process.and_then(|id| PROCESSES.with_borrow_mut(|all| all.remove(&id)));
    drop(process);
}

/// Waits up to `ms` (-1 is without end) for the end of a process and gives its status: -1 while it runs, -2 when
/// the wait was interrupted. `events` are what may run meanwhile, those of the process when there are none.
pub fn wait(process: Option<ProcId>, ms: i32, events: Option<Queue>) -> i32 {
    get(process).map_or(-1, |process| process.wait(ms, events))
}

/// Asks the process to end, and makes it a while later.
pub fn stop(process: Option<ProcId>) {
    if let Some(process) = get(process) {
        process.stop();
    }
}

/// Whether the process neither ended nor was asked to.
pub fn is_running(process: Option<ProcId>) -> bool {
    get(process).is_some_and(|it| !should_skip_stop(it.status.get(), it.stopped_time.get()))
}

/// The status of the process, below 0 while it runs.
pub fn status(process: Option<ProcId>) -> i32 {
    get(process).map_or(-1, |process| process.status.get())
}

/// The number of the process, which it keeps after its end.
pub fn pid(process: Option<ProcId>) -> i32 {
    get(process).map_or(0, |process| process.pid)
}

pub fn argv(process: Option<ProcId>) -> Rc<[CString]> {
    get(process).map_or_else(|| Rc::from([]), |process| process.argv.clone())
}

/// The input, output and error stream of the process.
pub fn streams(process: Option<ProcId>) -> [Option<StreamId>; 3] {
    get(process).map_or([None; 3], |it| [it.input, it.out, it.err])
}

/// Asks the terminal of a process, if it has one.
pub fn with_pty<T>(process: Option<ProcId>, ask: impl FnOnce(&dyn Pty) -> T) -> Option<T> {
    match &get(process)?.backend {
        Backend::Pty(pty) => Some(ask(pty.as_ref())),
        Backend::Uv(_) => None,
    }
}

/// Continues a process that was suspended in its terminal.
pub fn resume(process: Option<ProcId>) {
    if let Some(child) = process.and_then(ProcId::child) {
        with_pty(process, |pty| pty.resume(child));
    }
}

/// Ends the child processes of an editor that exits, and waits until each is reaped.
pub fn teardown() {
    let Some(ev_loop) = main_loop() else {
        return;
    };
    TEARING_DOWN.set(true);
    // Without events of its own a child may close, and leave the list, right here.
    for process in CHILDREN.with_borrow(Vec::clone) {
        if process.detach || process.is_pty() {
            put_or_run(ev_loop.events(), move || process.close_handles());
        } else {
            process.stop();
        }
    }
    while !CHILDREN.with_borrow(Vec::is_empty)
        || ev_loop.events().is_some_and(|events| !events.is_empty())
    {
        if !ev_loop.run_events() {
            loop_state::poll_live(ev_loop, -1);
        }
    }
    loop_state::unwatch_children();
}

fn exit_now_or_delayed(status: i32) {
    if EXIT_DELAY.get() != 0 {
        DELAYED_EXIT_STATUS.set(status);
        if let Some(main_loop) = main_loop() {
            main_loop.start_exit_delay_timer();
        }
        return;
    }
    if !reovim_base::editor_globals::exiting() {
        if reovim_base::editor_globals::ui_client_channel_id() != 0 {
            reovim_base::editor_globals::set_ui_client_exit_status(status);
            crate::startup::main_retired::os_exit(status);
        } else {
            assert!(status == 0);
            crate::event::lifecycle::leave::preserve_exit(None);
        }
    }
}
/// The exit delay timer runs once and needs no stop.
pub(crate) fn handle_process_exit_delay() {
    exit_on_closed_live(DELAYED_EXIT_STATUS.get());
}
fn exit_on_closed_live(status: i32) {
    loop_state::queue_fast(move || exit_now_or_delayed(status));
}
pub fn exit_on_closed_native(status: i32) {
    exit_on_closed_live(status);
}
#[unsafe(export_name = "exit_on_closed_chan")]
pub extern "C" fn entry_exit_on_closed_chan(status: i32) {
    exit_on_closed_live(status);
}

#[cfg(test)]
mod tests {
    use super::{
        ChildPid, ProcId, advance_wait_remaining, compute_exit_status, forget, is_running, next_id,
        pid, should_ignore_closed_during_teardown, should_skip_stop, status, streams, wait,
    };

    #[test]
    fn only_a_child_has_a_number_to_signal() {
        for pid in [i32::MIN, -1, 0, 1] {
            assert_eq!(ChildPid::of_spawn(pid), None);
        }
        assert_eq!(ChildPid::of_spawn(2).map(ChildPid::get), Some(2));
    }

    #[test]
    fn a_process_that_is_not_there_does_not_run() {
        assert_eq!(size_of::<Option<ProcId>>(), 8);
        for gone in [None, Some(next_id())] {
            assert!(!is_running(gone));
            assert_eq!((status(gone), pid(gone), wait(gone, 0, None)), (-1, 0, -1));
            assert_eq!(streams(gone), [None; 3]);
            forget(gone);
        }
    }

    #[test]
    fn exit_status_of_unix_and_windows_signals() {
        assert_eq!(compute_exit_status(0, 0, 0, false), 0);
        assert_eq!(compute_exit_status(42, 0, 0, false), 42);
        assert_eq!(compute_exit_status(0, 15, 0, false), 143);
        assert_eq!(compute_exit_status(7, 9, 0, true), 7);
        assert_eq!(compute_exit_status(0, 0, 9, true), 137);
    }

    #[test]
    fn wait_countdown_and_stop_teardown_predicates_match_contract() {
        assert_eq!(advance_wait_remaining(0, 0, 0), None);
        assert_eq!(advance_wait_remaining(-1, 0, 5_000_000), Some(-1));
        assert_eq!(advance_wait_remaining(50, 1_000_000, 11_000_000), Some(40));
        assert_eq!(advance_wait_remaining(10, 1_000_000, 11_000_000), None);

        assert!(should_ignore_closed_during_teardown(
            true, true, true, false
        ));
        assert!(should_ignore_closed_during_teardown(
            true, true, false, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            false, true, true, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            true, false, true, true
        ));
        assert!(!should_ignore_closed_during_teardown(
            true, true, false, false
        ));

        assert!(should_skip_stop(0, 0));
        assert!(should_skip_stop(-1, 123));
        assert!(!should_skip_stop(-1, 0));
    }
}
