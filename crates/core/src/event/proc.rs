//! Process lifetime, wait/kill policy and exit event sequencing.
use super::{
    libuv_proc_host,
    loop_state::{self, MainLoop, main_loop},
    multiqueue::{Queue, put_or_run},
    proc_host,
    stream::{self, StreamId},
};
use crate::os_shell::reovim_shell_free_argv;
use crate::runtime_rs::uv::legacy;
use core::{
    cell::{Cell, RefCell},
    ffi::c_void,
    mem::{self, MaybeUninit, offset_of},
    ptr,
    sync::atomic::{AtomicI32, Ordering},
};
use reovim_base::typed_refs::TypedRef;

/// Marker tag for Neovim `Proc` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcTag;

/// Zero-overhead typed non-null handle to a live `Proc`.
pub type ProcRef = TypedRef<ProcTag>;

/// Native process backend variant (`proc_host::KIND`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProcKind {
    Uv,
    Pty,
}

impl ProcKind {
    #[inline]
    const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            proc_host::UV_KIND => Some(Self::Uv),
            proc_host::PTY_KIND => Some(Self::Pty),
            _ => None,
        }
    }
}

pub(crate) type Internal = unsafe extern "C" fn(*mut c_void);
type Exit = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);

#[repr(C)]
pub(crate) struct NativeProc {
    pub(crate) kind: Cell<i32>,
    _pad0: i32,
    pub(crate) loop_: Cell<*mut c_void>,
    pub(crate) data: Cell<*mut c_void>,
    pub(crate) pid: Cell<i32>,
    pub(crate) status: Cell<i32>,
    pub(crate) refcount: Cell<i32>,
    pub(crate) exit_signal: Cell<u8>,
    _pad1: [u8; 3],
    pub(crate) stopped_time: Cell<u64>,
    _cwd: Cell<*mut c_void>,
    pub(crate) argv: Cell<*mut c_void>,
    _exepath: Cell<*mut c_void>,
    _env: Cell<*mut c_void>,
    pub(crate) input: Cell<Option<StreamId>>,
    _input_rest: [u64; 49],
    pub(crate) out: Cell<Option<StreamId>>,
    _out_rest: [u64; 57],
    pub(crate) err: Cell<Option<StreamId>>,
    _err_rest: [u64; 57],
    pub(crate) cb: Cell<Option<Exit>>,
    _pad2: [MaybeUninit<u8>; 8],
    pub(crate) internal_exit_cb: Cell<Option<Internal>>,
    pub(crate) internal_close_cb: Cell<Option<Internal>>,
    pub(crate) closed: Cell<bool>,
    pub(crate) detach: Cell<bool>,
    _overlapped: Cell<bool>,
    pub(crate) fwd_err: Cell<bool>,
    _noinherit: Cell<bool>,
    _pad3: [u8; 3],
    pub(crate) events: Cell<Option<Queue>>,
}

const _: () = {
    assert!(mem::size_of::<NativeProc>() == 1456 && mem::align_of::<NativeProc>() == 8);
    assert!(offset_of!(NativeProc, kind) == proc_host::KIND);
    assert!(offset_of!(NativeProc, loop_) == proc_host::LOOP);
    assert!(offset_of!(NativeProc, data) == proc_host::DATA);
    assert!(offset_of!(NativeProc, pid) == proc_host::PID);
    assert!(offset_of!(NativeProc, status) == proc_host::STATUS);
    assert!(offset_of!(NativeProc, refcount) == proc_host::REFCOUNT);
    assert!(offset_of!(NativeProc, exit_signal) == proc_host::EXIT_SIGNAL);
    assert!(offset_of!(NativeProc, stopped_time) == proc_host::STOPPED_TIME);
    assert!(offset_of!(NativeProc, _cwd) == libuv_proc_host::PROC_CWD);
    assert!(offset_of!(NativeProc, argv) == proc_host::ARGV);
    assert!(offset_of!(NativeProc, _exepath) == libuv_proc_host::PROC_EXEPATH);
    assert!(offset_of!(NativeProc, _env) == libuv_proc_host::PROC_ENV);
    assert!(offset_of!(NativeProc, input) == proc_host::INPUT);
    assert!(offset_of!(NativeProc, out) == proc_host::OUT);
    assert!(offset_of!(NativeProc, err) == proc_host::ERR);
    assert!(offset_of!(NativeProc, cb) == proc_host::CB);
    assert!(offset_of!(NativeProc, internal_exit_cb) == proc_host::INTERNAL_EXIT_CB);
    assert!(offset_of!(NativeProc, internal_close_cb) == proc_host::INTERNAL_CLOSE_CB);
    assert!(offset_of!(NativeProc, closed) == proc_host::CLOSED);
    assert!(offset_of!(NativeProc, detach) == proc_host::DETACH);
    assert!(offset_of!(NativeProc, fwd_err) == proc_host::FWD_ERR);
    assert!(offset_of!(NativeProc, events) == proc_host::EVENTS);
};

mod sealed {
    use super::NativeProc;
    use core::{ffi::c_void, ptr::NonNull};

    /// Borrowed typed handle over a live native `Proc`.
    #[derive(Clone, Copy)]
    pub(crate) struct LiveProc<'a> {
        inner: &'a NativeProc,
    }

    impl<'a> LiveProc<'a> {
        /// # Safety
        /// If non-null, `ptr` must point to a live `NativeProc` for `'a`.
        #[inline(always)]
        pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
            NonNull::new(ptr.cast::<NativeProc>()).map(|p| Self {
                // SAFETY: Caller guarantees `ptr` points to a live `NativeProc` for `'a`.
                inner: unsafe { &*p.as_ptr() },
            })
        }

        #[inline(always)]
        pub(crate) const fn raw(self) -> &'a NativeProc {
            self.inner
        }
    }
}
pub(crate) use sealed::LiveProc;

impl<'a> LiveProc<'a> {
    #[inline(always)]
    pub(crate) fn as_ptr(self) -> *mut c_void {
        ptr::from_ref(self.raw()).cast_mut().cast()
    }

    #[inline(always)]
    fn kind(self) -> Option<ProcKind> {
        ProcKind::from_raw(self.raw().kind.get())
    }

    #[inline(always)]
    fn inc_ref(self) {
        let r = &self.raw().refcount;
        r.set(r.get().wrapping_add(1));
    }

    #[inline(always)]
    fn dec_ref(self) -> i32 {
        let r = &self.raw().refcount;
        let next = r.get().wrapping_sub(1);
        r.set(next);
        next
    }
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

thread_local! {
    /// The running child processes, in the order of their start. `proc_spawn` puts a process in, whose caller keeps
    /// it until the close callback; `proc_decref` takes it out before that callback.
    static CHILDREN: RefCell<Vec<LiveProc<'static>>> = const { RefCell::new(Vec::new()) };
}

/// The child process at `index` of the running ones.
pub fn child_at(index: usize) -> Option<*mut c_void> {
    CHILDREN.with_borrow(|children| children.get(index).map(|child| child.as_ptr()))
}

fn remove_child(lp: LiveProc<'_>) {
    CHILDREN.with_borrow_mut(|children| {
        if !children.is_empty() {
            let at = children
                .iter()
                .position(|child| ptr::eq(child.raw(), lp.raw()));
            children.remove(at.expect("proc missing from loop children"));
        }
    });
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
        remaining = next;
        before = now;
    }
}
fn close_streams_live(lp: LiveProc<'_>) {
    let raw = lp.raw();
    for stream in [&raw.input, &raw.out, &raw.err] {
        stream::may_close(stream.get());
    }
}
fn free_live(lp: LiveProc<'_>) {
    let raw = lp.raw();
    let argv = raw.argv.get();
    if !argv.is_null() {
        // SAFETY: `lp` owns its heap-allocated `argv` array.
        unsafe { reovim_shell_free_argv(argv.cast()) };
        raw.argv.set(ptr::null_mut());
    }
}
/// Tells the owner of a process that it ended and its handles are closed.
///
/// # Safety
/// `process` is a live `Proc`.
unsafe fn close_event(process: *mut c_void) {
    // SAFETY: As above.
    let Some(lp) = (unsafe { LiveProc::from_raw(process) }) else {
        return;
    };
    let raw = lp.raw();
    if let Some(cb) = raw.cb.get() {
        // SAFETY: `cb` and `DATA` were registered on `lp` before exit dispatch.
        unsafe {
            cb(lp.as_ptr(), raw.status.get(), raw.data.get());
        }
    } else {
        free_live(lp);
    }
}
/// # Safety
/// Caller passes a live `Proc` registered in its `Loop::children` on the event loop thread.
pub unsafe extern "C" fn reovim_event_proc_decref(p: *mut c_void) {
    // SAFETY: Caller guarantees `p` is a live `Proc` that `proc_spawn` started.
    unsafe {
        let Some(lp) = LiveProc::from_raw(p) else {
            return;
        };
        if lp.dec_ref() != 0 {
            return;
        }
        remove_child(lp);
        let process = lp.as_ptr();
        put_or_run(lp.raw().events.get(), move || close_event(process));
    }
}
fn close_live(lp: LiveProc<'_>) {
    let raw = lp.raw();
    let kind = lp.kind();
    let closed = raw.closed.get();
    let detach = raw.detach.get();
    if should_ignore_closed_during_teardown(
        proc_host::proc_hf::tearing_down().load(Ordering::Relaxed),
        closed,
        detach,
        kind == Some(ProcKind::Pty),
    ) {
        return;
    }
    assert!(!closed);
    raw.closed.set(true);
    // SAFETY: `lp` is a live `Proc` on the event loop thread.
    unsafe {
        if detach && kind == Some(ProcKind::Uv) {
            legacy::unref_handle(legacy::process_slot(lp.as_ptr()));
        }
        match kind {
            Some(ProcKind::Uv) => super::libuv_proc::close(lp.as_ptr()),
            Some(ProcKind::Pty) => super::libuv_proc::retired::pty_proc_close(lp.as_ptr()),
            None => {}
        }
    }
}
fn stop_live(lp: LiveProc<'_>) {
    let raw = lp.raw();
    if should_skip_stop(raw.status.get(), raw.stopped_time.get()) {
        return;
    }
    let kind = lp.kind();
    raw.stopped_time
        .set(reovim_base::uv_native::os::uv_hrtime());
    match kind {
        Some(ProcKind::Uv) => {
            raw.exit_signal.set(proc_host::TERM_SIGNAL as u8);
            let _ = crate::os_proc::os_proc_tree_kill(raw.pid.get(), proc_host::TERM_SIGNAL);
        }
        Some(ProcKind::Pty) => {
            raw.exit_signal.set(proc_host::HUP_SIGNAL as u8);
            close_streams_live(lp);
            // SAFETY: `lp` is a live PTY `Proc` on the event loop thread.
            unsafe {
                super::libuv_proc::retired::pty_proc_close_master(lp.as_ptr());
            }
        }
        None => {}
    }
    if let Some(ev_loop) = main_loop() {
        ev_loop.start_children_kill_timer();
    }
}
pub(crate) fn handle_process_kill_timer() {
    // The callbacks of the children run later, from their events.
    CHILDREN.with_borrow(|children| {
        for lp in children {
            let raw = lp.raw();
            let time = raw.stopped_time.get();
            if raw.status.get() >= 0 || time == 0 {
                continue;
            }
            if lp.kind() != Some(ProcKind::Pty) || time == u64::MAX {
                raw.exit_signal.set(proc_host::KILL_SIGNAL as u8);
                let _ = crate::os_proc::os_proc_tree_kill(raw.pid.get(), proc_host::KILL_SIGNAL);
            } else {
                raw.exit_signal.set(proc_host::TERM_SIGNAL as u8);
                let _ = crate::os_proc::os_proc_tree_kill(raw.pid.get(), proc_host::TERM_SIGNAL);
                raw.stopped_time.set(u64::MAX);
                if let Some(ev_loop) = main_loop() {
                    ev_loop.start_children_kill_timer();
                }
            }
        }
    });
}
/// Closes the streams of a process that did not start.
fn discard_streams(raw: &NativeProc) {
    for stream in [&raw.input, &raw.out, &raw.err] {
        if let Some(stream) = stream.take() {
            stream.discard();
        }
    }
}
fn spawn_live(lp: LiveProc<'static>, input: bool, out: bool, err: bool) -> i32 {
    let raw = lp.raw();
    assert!(!(err && raw.fwd_err.get()));
    if main_loop().is_none() {
        return -1;
    }
    let kind = lp.kind().expect("unknown proc kind");
    // A stream that the process does not have is none, and none counts as closed.
    let mut pipes = 0;
    for (slot, enabled) in [(&raw.input, input), (&raw.out, out), (&raw.err, err)] {
        let pipe = enabled.then(StreamId::pipe).transpose();
        pipes = pipes.min(pipe.as_ref().map_or_else(|error| error.0, |_| 0));
        slot.set(pipe.unwrap_or(None));
    }
    if pipes != 0 {
        discard_streams(raw);
        free_live(lp);
        raw.status.set(-1);
        return pipes;
    }
    // SAFETY: `lp` is a live initialized `Proc` on the event loop thread.
    let status = unsafe {
        let status = match kind {
            ProcKind::Uv => super::libuv_proc::spawn(lp.as_ptr()),
            ProcKind::Pty => super::libuv_proc::retired::pty_proc_spawn(lp.as_ptr()),
        };
        if status != 0 {
            discard_streams(raw);
            if kind == ProcKind::Uv {
                legacy::close_handle(legacy::process_slot(lp.as_ptr()), None);
            } else {
                close_live(lp);
            }
        }
        status
    };
    if status != 0 {
        free_live(lp);
        raw.status.set(-1);
        return status;
    }
    for stream in [&raw.input, &raw.out, &raw.err] {
        if let Some(stream) = stream.get() {
            let process = lp.as_ptr();
            // SAFETY: the reference that is counted here keeps the process until the stream gives it back.
            stream.on_closed(move || unsafe { reovim_event_proc_decref(process) });
            lp.inc_ref();
        }
    }
    raw.internal_exit_cb.set(Some(on_exit_native));
    raw.internal_close_cb.set(Some(reovim_event_proc_decref));
    lp.inc_ref();
    CHILDREN.with_borrow_mut(|children| children.push(lp));
    0
}
/// Ends the child processes of an editor that exits, and waits until each is reaped.
pub fn teardown() {
    let Some(ev_loop) = main_loop() else {
        return;
    };
    proc_host::proc_hf::tearing_down().store(true, Ordering::Relaxed);
    // Without events of its own a child may close, and leave the list, right here.
    for lp in CHILDREN.with_borrow(Vec::clone) {
        if lp.raw().detach.get() || lp.kind() == Some(ProcKind::Pty) {
            // SAFETY: The queue of the loop is live, and `lp` until its close callback.
            let process = lp.as_ptr();
            put_or_run(ev_loop.events(), move || unsafe { close_handles(process) });
        } else {
            stop_live(lp);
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
fn wait_live(lp: LiveProc<'_>, ms: i32, mut events: Option<Queue>) -> i32 {
    let Some(ev_loop) = main_loop() else {
        return -1;
    };
    let raw = lp.raw();
    if raw.refcount.get() == 0 {
        let status = raw.status.get();
        process(ev_loop, raw.events.get(), 0);
        return status;
    }
    if events.is_none() {
        events = raw.events.get();
    }
    lp.inc_ref();
    // SAFETY: `lp` is a live `Proc` on the event loop thread; `got_int` is main-thread state.
    unsafe {
        until(ev_loop, events, ms as i64, || {
            reovim_base::editor_globals::got_int() || raw.refcount.get() == 1
        });
        if reovim_base::editor_globals::got_int() {
            reovim_base::editor_globals::set_got_int(false);
            stop_live(lp);
            if ms == -1 {
                until(ev_loop, events, -1, || raw.refcount.get() == 1);
            } else {
                process(ev_loop, events, 0);
            }
            raw.status.set(-2);
        }
        if raw.refcount.get() == 1 {
            reovim_event_proc_decref(lp.as_ptr());
            let events = raw.events.get();
            loop_state::run_waiting(events);
        } else {
            lp.dec_ref();
        }
    }
    raw.status.get()
}
/// Reads what a process that ended has left in `stream`.
fn flush_live(lp: LiveProc<'_>, stream: Option<StreamId>) {
    let Some(stream) = stream.and_then(StreamId::get) else {
        return;
    };
    if stream.closed.get() {
        return;
    }
    let is_pty = lp.kind() == Some(ProcKind::Pty);
    let mut maximum = usize::MAX;
    if proc_host::WINDOWS || !is_pty || proc_host::proc_hf::tearing_down().load(Ordering::Relaxed) {
        let size = stream
            .handle
            .receive_buffer_size()
            .map_or(legacy::BLOCK_SIZE, |size| size as usize);
        maximum = stream.read_count().wrapping_add(size);
    }
    while !stream.closed.get() && stream.read_count() < maximum {
        let before = stream.read_count();
        if is_pty && !stream.did_eof() {
            // SAFETY: `lp` is a live PTY process on the event loop thread.
            unsafe { super::libuv_proc::retired::pty_proc_flush_master(lp.as_ptr()) };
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
///
/// # Safety
/// `process` is a live `Proc`.
unsafe fn close_handles(process: *mut c_void) {
    // SAFETY: As above.
    let Some(lp) = (unsafe { LiveProc::from_raw(process) }) else {
        return;
    };
    proc_host::proc_hf::exit_delay().fetch_add(1, Ordering::Relaxed);
    flush_live(lp, lp.raw().out.get());
    flush_live(lp, lp.raw().err.get());
    close_streams_live(lp);
    close_live(lp);
    proc_host::proc_hf::exit_delay().fetch_sub(1, Ordering::Relaxed);
}
/// The status that an exit during the last output of a process waits with.
static DELAYED_EXIT_STATUS: AtomicI32 = AtomicI32::new(0);

fn exit_now_or_delayed(status: i32) {
    if proc_host::proc_hf::exit_delay().load(Ordering::Relaxed) != 0 {
        DELAYED_EXIT_STATUS.store(status, Ordering::Relaxed);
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
            // SAFETY: Without a message there is no text to keep.
            unsafe { crate::startup::main_retired::preserve_exit(ptr::null()) };
        }
    }
}
/// The exit delay timer runs once and needs no stop.
pub(crate) fn handle_process_exit_delay() {
    exit_on_closed_live(DELAYED_EXIT_STATUS.load(Ordering::Relaxed));
}
fn exit_on_closed_live(status: i32) {
    loop_state::queue_fast(move || exit_now_or_delayed(status));
}
pub fn exit_on_closed_native(status: i32) {
    exit_on_closed_live(status);
}
unsafe extern "C" fn on_exit_native(p: *mut c_void) {
    // SAFETY: Invoked on process exit with live `Proc` `p`.
    unsafe {
        let Some(lp) = LiveProc::from_raw(p) else {
            return;
        };
        let queue = lp.raw().events.get();
        let target_queue = if queue.is_none() {
            loop_state::main_events()
        } else {
            queue
        };
        let process = lp.as_ptr();
        put_or_run(target_queue, move || close_handles(process));
    }
}
macro_rules! export {
    (proc_ret $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $default:expr) => {
        export!(@proc $c_name, $entry, ($($arg: $ty),*) -> $ret, $kernel, $default);
        pub use $entry as $helper;
    };
    (proc_void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(proc_void $c_name, $entry, $kernel);
        pub use $entry as $helper;
    };
    (proc_void $c_name:literal, $entry:ident, $kernel:ident) => {
        export!(@proc $c_name, $entry, () -> (), $kernel, ());
    };
    (@proc $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $kernel:ident, $default:expr) => {
        export!(@emit $c_name, $entry, (p: *mut c_void $(, $arg: $ty)*) -> $ret, {
            // SAFETY: Caller passes a live `Proc` on the event loop thread.
            match unsafe { LiveProc::from_raw(p) } {
                Some(lp) => $kernel(lp $(, $arg)*),
                None => $default,
            }
        });
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[unsafe(export_name = $c_name)]
        pub extern "C" fn $entry($($arg: $ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C process entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
export!(proc_ret "proc_spawn", entry_proc_spawn, reovim_event_proc_proc_spawn, spawn_live, (input: bool, out: bool, err: bool) -> i32, -1);
export!(proc_void "proc_close_streams", entry_proc_close_streams, close_streams_live);
export!(proc_ret "proc_wait", entry_proc_wait, reovim_event_proc_proc_wait, wait_live, (ms: i32, events: Option<Queue>) -> i32, -1);
export!(proc_void "proc_stop", entry_proc_stop, reovim_event_proc_proc_stop, stop_live);
export!(proc_void "proc_free", entry_proc_free, reovim_event_proc_proc_free, free_live);
export!(entry "exit_on_closed_chan", entry_exit_on_closed_chan, exit_on_closed_live, (status: i32) -> ());

#[cfg(test)]
mod tests {
    use super::{
        ProcKind, advance_wait_remaining, proc_host, should_ignore_closed_during_teardown,
        should_skip_stop,
    };

    #[test]
    fn proc_kind_decodes_known_and_unknown_variants() {
        assert_eq!(ProcKind::from_raw(proc_host::UV_KIND), Some(ProcKind::Uv));
        assert_eq!(ProcKind::from_raw(proc_host::PTY_KIND), Some(ProcKind::Pty));
        assert_eq!(ProcKind::from_raw(-1), None);
        assert_eq!(ProcKind::from_raw(2), None);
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
