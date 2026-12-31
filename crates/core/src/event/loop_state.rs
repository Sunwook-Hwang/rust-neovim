//! Loop scheduling and shutdown own their queue transitions in Rust.
use super::multiqueue::{Event, Queue};
use crate::runtime_rs::uv::{
    Waker,
    main_loop::{self, RunMode},
    os,
    signal::{SignalId, signal_new, signal_start, signal_stop},
    timer::{TimerId, timer_new, timer_start, timer_stop},
    wakeup,
};
use core::{
    cell::{Cell, RefCell},
    marker::PhantomData,
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// What the main loop has besides its libuv part. The loop is there from `loop_init` to `loop_close`, in the thread
/// of the editor.
struct EventLoop {
    events: Cell<Option<Queue>>,
    fast_events: Cell<Option<Queue>>,
    resize_events: Cell<Option<Queue>>,
    before_blocking: Cell<Option<Queue>>,
    timers: Cell<Option<Timers>>,
    /// One-shot callback to resume throttle-paused `:terminal` PTYs on the next loop poll,
    /// independent of `events` so non-main-queue waits (`jobwait`, `rpcrequest`, `system()`,
    /// `vim.wait(..., true)`, `:sleep`, hit-enter) keep draining paused PTYs without deadlock.
    terminal_resume: Cell<Option<fn()>>,
    /// Whether the timer of the running poll ran.
    poll_expired: Cell<bool>,
    /// When the last wait for an event ended; `None` before the first.
    woke: Cell<Option<Instant>>,
    closing: Cell<bool>,
}

/// The handles that the main loop keeps for itself.
#[derive(Clone, Copy)]
struct Timers {
    poll: TimerId,
    children_kill: TimerId,
    exit_delay: TimerId,
    /// One-shot frame boundary timer for 16 ms coalesced non-key redraws.
    redraw: TimerId,
    /// Tells that a child process of a pseudo terminal changed.
    children: SignalId,
}

thread_local! {
    static LOOP: EventLoop = const {
        EventLoop {
            events: Cell::new(None),
            fast_events: Cell::new(None),
            resize_events: Cell::new(None),
            before_blocking: Cell::new(None),
            timers: Cell::new(None),
            terminal_resume: Cell::new(None),
            poll_expired: Cell::new(false),
            woke: Cell::new(None),
            closing: Cell::new(false),
        }
    };
}

/// The live main loop. Whoever has one got it from [`main_loop`], in the thread of the editor.
#[derive(Clone, Copy)]
pub(crate) struct MainLoop(PhantomData<*mut ()>);

impl MainLoop {
    pub(crate) fn events(self) -> Option<Queue> {
        LOOP.with(|state| state.events.get())
    }

    pub(crate) fn fast_events(self) -> Option<Queue> {
        LOOP.with(|state| state.fast_events.get())
    }

    /// Runs the waiting events of the loop and tells whether there were any.
    pub(crate) fn run_events(self) -> bool {
        run_waiting(self.events())
    }

    fn start(self, timer: impl Fn(&Timers) -> TimerId, ms: u64, call: fn()) {
        if let Some(timers) = LOOP.with(|state| state.timers.get()) {
            // A loop that closes starts no timer any more.
            let _ = timer_start(timer(&timers), ms, 0, call);
        }
    }

    /// Looks after the stopped children in two seconds.
    pub(crate) fn start_children_kill_timer(self) {
        self.start(
            |timers| timers.children_kill,
            2000,
            super::proc::handle_process_kill_timer,
        );
    }

    /// Calls `proc::handle_process_exit_delay` in the next turn of the loop.
    pub(crate) fn start_exit_delay_timer(self) {
        self.start(
            |timers| timers.exit_delay,
            0,
            super::proc::handle_process_exit_delay,
        );
    }

    fn recursive(self) -> i32 {
        reovim_base::editor_globals::running_polls()
    }

    fn set_recursive(self, value: i32) {
        reovim_base::editor_globals::set_running_polls(value);
    }
}

/// Calls `changed` when the signal `number` tells that a child process changed, in place of what was called before.
pub fn watch_children(number: i32, changed: impl FnMut(i32) + 'static) {
    if let Some(timers) = LOOP.with(|state| state.timers.get()) {
        let _ = signal_start(timers.children, number, changed);
    }
}

pub fn unwatch_children() {
    if let Some(timers) = LOOP.with(|state| state.timers.get()) {
        let _ = signal_stop(timers.children);
    }
}

/// Pure Safe Rust selection of `uv_run` mode for `poll_uv`.
#[inline]
const fn poll_run_mode(ms: i64) -> RunMode {
    if ms == 0 {
        RunMode::NoWait
    } else {
        RunMode::Once
    }
}

/// Pure Safe Rust selection of `uv_run` mode during `loop_close`.
#[inline]
const fn close_run_mode(didstop: bool) -> RunMode {
    if didstop {
        RunMode::Default
    } else {
        RunMode::NoWait
    }
}

/// Pure Safe Rust 2-second hang detection predicate for `loop_close`.
#[inline]
const fn close_timed_out(now_ns: u64, start_ns: u64) -> bool {
    now_ns.wrapping_sub(start_ns) / 1_000_000_000 >= 2
}

/// Runs the events of `queue` and tells whether there were any.
#[inline]
pub fn run_waiting(queue: Option<Queue>) -> bool {
    queue.is_some_and(Queue::run)
}

/// The calls that other threads have for the main loop.
struct Scheduled {
    /// Whether the loop takes calls.
    open: bool,
    waker: Option<Waker>,
    calls: Vec<(Turn, Box<dyn FnOnce() + Send>)>,
}
/// When a call from another thread runs.
enum Turn {
    Fast,
    /// With the events, behind those that the fast events before it put there.
    Deferred,
}

static SCHEDULED: Mutex<Scheduled> = Mutex::new(Scheduled {
    open: false,
    waker: None,
    calls: Vec::new(),
});

fn scheduled() -> MutexGuard<'static, Scheduled> {
    SCHEDULED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn handle_loop_wakeup() {
    let Some(fast) = fast_events() else {
        return;
    };
    for (turn, call) in scheduled().calls.drain(..) {
        match turn {
            Turn::Fast => fast.put_event(call),
            Turn::Deferred => {
                DEFERRED.with_borrow_mut(|calls| calls.push_back(call));
                fast.put(put_deferred);
            }
        }
    }
}

/// Puts the first call of [`DEFERRED`] behind the events.
fn put_deferred() {
    let call = DEFERRED.with_borrow_mut(VecDeque::pop_front);
    if let (Some(call), Some(events)) = (call, main_events()) {
        events.put_event(call);
    }
}
thread_local! {
    /// The calls for which a [`put_deferred`] waits in the fast events.
    static DEFERRED: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}
fn init_live() {
    main_loop::init();
    crate::runtime_rs::uv::attach_if_main(crate::runtime_rs::uv::raw_main_loop());
    let handle = "a new loop has room for its handles";
    let timers = Timers {
        poll: timer_new().expect(handle),
        children_kill: timer_new().expect(handle),
        exit_delay: timer_new().expect(handle),
        redraw: timer_new().expect(handle),
        children: signal_new().expect(handle),
    };
    reovim_base::redraw_coalesce::reset();
    let events = Queue::root(Some(on_put));
    reovim_base::editor_globals::set_running_polls(0);
    LOOP.with(|state| {
        state.closing.set(false);
        state.timers.set(Some(timers));
        state.terminal_resume.set(None);
        state.resize_events.set(Some(events.child()));
        state.before_blocking.set(Some(events.child()));
        state.events.set(Some(events));
        state.fast_events.set(Some(events.child()));
    });
    // As in Neovim, a loop that could not get this handle runs on: what other threads want is taken with nothing to
    // wake the loop for it.
    let waker = wakeup(handle_loop_wakeup).ok();
    let mut scheduled = scheduled();
    scheduled.waker = waker;
    scheduled.open = true;
}
use core::sync::atomic::{AtomicUsize, Ordering};
use reovim_base::own_work;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// How many `TurnsAreSeen` there are.
static TURNS_ARE_SEEN: AtomicUsize = AtomicUsize::new(0);

/// While it lives, every poll turns the loop, also when nothing waits: Lua has a handle that libuv calls on every
/// turn of the loop, or asked for the number of turns.
pub struct TurnsAreSeen(());

impl TurnsAreSeen {
    #[must_use]
    pub fn begin() -> Self {
        TURNS_ARE_SEEN.fetch_add(1, Ordering::Relaxed);
        Self(())
    }
}

impl Drop for TurnsAreSeen {
    fn drop(&mut self) {
        TURNS_ARE_SEEN.fetch_sub(1, Ordering::Relaxed);
    }
}

/// How a poll of the loop ended.
enum Polled {
    /// The loop turned, or an event of its own queue ran.
    Turned { expired: bool },
    /// Nothing was due, so that the turn was left out.
    NothingDue(NothingDue),
}

/// Work of this length can leave much freed memory, and giving all of it back is less than a hundredth of it.
const LONG_WORK: Duration = Duration::from_millis(1);

/// Before a wait: an editor with nothing to do does not keep the memory that its last work freed.
fn give_memory_back() {
    let woke = LOOP.with(|state| state.woke.get());
    let long = woke.is_none_or(|woke| woke.elapsed() >= LONG_WORK);
    reovim_base::allocation::give_back(long);
}

/// Polls the loop. With `may_know`, an answer of the kernel that still counts is enough, see `own_work`.
fn poll_uv(lp: MainLoop, ms: i64, may_know: bool) -> Polled {
    let recursive = lp.recursive();
    lp.set_recursive(recursive.wrapping_add(1));
    if recursive != 0 {
        std::process::abort();
    }
    // The timer runs only for a wait with an end: a poll before a key does not look it up.
    let timer = (ms > 0)
        .then(|| LOOP.with(|state| state.timers.get()))
        .flatten()
        .map(|timers| timers.poll);
    if let Some(timer) = timer {
        LOOP.with(|state| state.poll_expired.set(false));
        let expired = || LOOP.with(|state| state.poll_expired.set(true));
        let _ = timer_start(timer, ms as u64, ms as u64, expired);
    }
    // Only macOS tells for less than a turn costs whether an event waits, see `kernel_event_waits`.
    if cfg!(target_os = "macos") && ms == 0 && TURNS_ARE_SEEN.load(Ordering::Relaxed) == 0 {
        // Before a key mostly nothing is due, and then a turn of the loop does nothing.
        if main_loop::due_in() != 0 {
            let now = main_loop::now();
            if may_know && own_work::none_since(now) {
                lp.set_recursive(recursive);
                return Polled::NothingDue(NothingDue { from_kernel: false });
            }
            // Asked once, of a queue with an event in it: does this kernel count?
            static COUNTS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let counts = *COUNTS.get_or_init(|| {
                let waker = scheduled().waker.clone();
                waker.is_some_and(|waker| {
                    waker.wake();
                    main_loop::kernel_event_waits()
                })
            });
            if counts && !main_loop::kernel_event_waits() {
                lp.set_recursive(recursive);
                own_work::kernel_had_none(now);
                return Polled::NothingDue(NothingDue { from_kernel: true });
            }
        }
    }
    if ms != 0 {
        give_memory_back();
    }
    reovim_base::terminal_throttle::begin_loop_turn();
    main_loop::run(poll_run_mode(ms));
    if ms != 0 {
        LOOP.with(|state| state.woke.set(Some(Instant::now())));
    }
    own_work::done();
    let expired = timer.is_some_and(|timer| {
        let _ = timer_stop(timer);
        LOOP.with(|state| state.poll_expired.get())
    });
    lp.set_recursive(lp.recursive().wrapping_sub(1));
    Polled::Turned { expired }
}

fn poll_and_run(lp: MainLoop, ms: i64, may_know: bool, run_terminal_resume: bool) -> Polled {
    let resume = if run_terminal_resume {
        LOOP.with(|state| state.terminal_resume.take())
    } else {
        None
    };
    let has_resume = resume.is_some();
    let effective_ms = if has_resume { 0 } else { ms };
    let polled = poll_uv(lp, effective_ms, may_know && !has_resume);
    let had_events = run_waiting(lp.fast_events());
    if let Some(resume) = resume {
        resume();
    }
    match polled {
        Polled::NothingDue(_) if had_events || has_resume => Polled::Turned { expired: false },
        polled => polled,
    }
}

pub(crate) fn poll_live(lp: MainLoop, ms: i64) -> bool {
    matches!(
        poll_and_run(lp, ms, false, true),
        Polled::Turned { expired: true }
    )
}

/// The editor's main loop, the only one there is; `None` before `loop_init`, after `loop_close` and in another thread.
pub(crate) fn main_loop() -> Option<MainLoop> {
    LOOP.with(|state| state.fast_events.get())
        .map(|_| MainLoop(PhantomData))
}

/// The queue of the main loop; `None` before `loop_init` and after `loop_close`.
#[inline]
pub fn main_events() -> Option<Queue> {
    main_loop().and_then(MainLoop::events)
}

/// The queue that every poll of the main loop empties.
#[inline]
pub fn fast_events() -> Option<Queue> {
    main_loop().and_then(MainLoop::fast_events)
}

/// A child of [`main_events`] for a new size of the screen, which the more-prompt handles too.
#[inline]
pub fn resize_events() -> Option<Queue> {
    LOOP.with(|state| state.resize_events.get())
}

/// A child of [`main_events`] that is emptied before the editor blocks for a key.
#[inline]
pub fn before_blocking() -> Option<Queue> {
    LOOP.with(|state| state.before_blocking.get())
}

/// Runs what waits in the events of the main loop. Without events it polls the loop for up to `ms` milliseconds
/// (`-1`: until an event).
pub fn run_or_poll(ms: i64) {
    if let Some(lp) = main_loop()
        && !lp.run_events()
    {
        poll_live(lp, ms);
    }
}

/// As [`run_or_poll`], with only the fast events of the main loop.
pub fn run_fast_or_poll(ms: i64) {
    if let Some(lp) = main_loop()
        && !run_waiting(lp.fast_events())
    {
        poll_live(lp, ms);
    }
}

/// True from the moment the main loop begins to close.
pub fn main_loop_is_closing() -> bool {
    main_loop().is_some_and(|_| LOOP.with(|state| state.closing.get()))
}

/// How many events other threads scheduled that the main loop did not take over yet.
pub fn scheduled_events() -> usize {
    scheduled().calls.len()
}

/// Drops the scheduled and the fast events of the main loop.
pub fn purge_scheduled() {
    if let Some(lp) = main_loop() {
        purge_live(lp);
    }
}

/// Polls the editor's main loop for up to `ms` milliseconds (`-1`: until an event) and tells whether
/// the time ran out.
pub fn poll_main_loop(ms: i64) -> bool {
    main_loop().is_some_and(|lp| poll_live(lp, ms))
}

/// The main loop was polled and had nothing to do: no callback ran, no timer was due and the kernel had no event.
///
/// Until this process does something that can make work, such as run a command, a callback or a script, one more poll
/// finds only what came from outside in that moment. That has no order with what runs here, so the next key may find
/// it as well, and whoever holds this may leave that poll out. It is passed on by value for that: nothing that runs
/// in between can keep it valid by mistake, as it could with a flag.
///
/// From one key to the next the loop is asked again for its timers and handles, which takes no system call. The kernel
/// is asked again when this process did something that can make an event, which `own_work` keeps track of, and in
/// each new millisecond of the loop's clock, for a descriptor that another process made ready.
#[must_use]
pub struct NothingDue {
    from_kernel: bool,
}

impl NothingDue {
    /// Whether the kernel was asked in this poll, and not for a key before.
    pub fn is_from_kernel(&self) -> bool {
        self.from_kernel
    }
}

/// Polls the main loop for what is due before a key.
pub fn poll_due() -> Option<NothingDue> {
    match poll_and_run(main_loop()?, 0, true, false) {
        Polled::NothingDue(due) => Some(due),
        Polled::Turned { .. } => None,
    }
}

/// Schedules `call` to run once on the next loop poll after libuv polling and `fast_events`,
/// regardless of which wait loop (`jobwait`, `rpcrequest`, `system()`, `vim.wait`, `:sleep`,
/// hit-enter, or the main input loop) is polling.
pub fn schedule_terminal_resume(call: fn()) {
    LOOP.with(|state| state.terminal_resume.set(Some(call)));
    on_put();
}

/// Cancels any scheduled terminal resume callback.
pub fn clear_terminal_resume() {
    LOOP.with(|state| state.terminal_resume.set(None));
}

/// Wakes the main loop, which then runs `call`. Any thread may do this.
pub fn schedule_fast(call: impl FnOnce() + Send + 'static) {
    schedule(Turn::Fast, Box::new(call));
}

fn schedule(turn: Turn, call: Box<dyn FnOnce() + Send>) {
    own_work::done();
    let mut scheduled = scheduled();
    if scheduled.open {
        scheduled.calls.push((turn, call));
        if let Some(waker) = &scheduled.waker {
            waker.wake();
        }
    }
}

/// Arms the shared 16 ms frame-coalescing wake timer if the main loop is open.
pub fn arm_redraw_timer(delay_ms: u64) {
    if let Some(lp) = main_loop() {
        lp.start(|timers| timers.redraw, delay_ms, handle_redraw_timer);
    }
}

/// Stops the shared 16 ms frame-coalescing wake timer (e.g. on user key or explicit redraw).
pub fn stop_redraw_timer() {
    if let Some(timers) = LOOP.with(|state| state.timers.get()) {
        let _ = timer_stop(timers.redraw);
    }
}

/// Marks a non-key redraw as deferred for the current 16 ms frame and arms the wake timer once.
pub fn schedule_deferred_redraw() {
    if let Some(delay_ms) = reovim_base::redraw_coalesce::mark_deferred() {
        arm_redraw_timer(delay_ms);
    }
}

/// A key of the user ends the frame. Whether a redraw was put off that has to be done before the key.
pub fn notify_user_key_for_redraw() -> bool {
    let is_put_off = reovim_base::redraw_coalesce::has_deferred();
    if reovim_base::redraw_coalesce::on_user_key() {
        stop_redraw_timer();
    }
    is_put_off
}

fn handle_redraw_timer() {
    reovim_base::redraw_coalesce::on_timer_fired();
    queue(|| {});
}

/// Runs `call` from the events of the main loop.
pub fn queue(call: impl FnOnce() + 'static) {
    if let Some(events) = main_events() {
        events.put(call);
    }
}

/// Runs `call` from the fast events of the main loop.
pub fn queue_fast(call: impl FnOnce() + 'static) {
    if let Some(events) = fast_events() {
        events.put(call);
    }
}

/// Wakes the main loop, which then puts `call` behind its events. Any thread may do this.
pub fn defer(call: impl FnOnce() + Send + 'static) {
    schedule(Turn::Deferred, Box::new(call));
}

/// A queue that takes the place of [`main_events`] for a while: an event in one of its children ends a poll as well.
pub fn root_of_loop() -> Queue {
    Queue::root(Some(on_put))
}

/// Ends the running poll, because an event waits.
fn on_put() {
    if let Some(lp) = main_loop()
        && lp.recursive() != 0
    {
        main_loop::stop();
    }
}

fn close_live(wait: bool) -> bool {
    let mut result = true;
    LOOP.with(|state| state.closing.set(true));
    let (never_run, waker) = {
        let mut scheduled = scheduled();
        scheduled.open = false;
        (
            core::mem::take(&mut scheduled.calls),
            scheduled.waker.take(),
        )
    };
    drop((never_run, waker));
    // Closes the handles of the registry, with those of the loop itself.
    crate::runtime_rs::uv::close_if_main(crate::runtime_rs::uv::raw_main_loop());
    let start = if wait { os::hrtime_ns() } else { 0 };
    let mut didstop = false;
    loop {
        main_loop::run(close_run_mode(didstop));
        if main_loop::close() || !wait {
            break;
        }
        if close_timed_out(os::hrtime_ns(), start) {
            result = false;
            super::libuv_proc::retired::reovim_event_loop_report_hang();
            break;
        }
        if !didstop {
            main_loop::stop();
            main_loop::close_handles();
            didstop = true;
        }
    }
    // From here on there is no main loop, see `main_loop`.
    let queues = LOOP.with(|state| {
        state.timers.set(None);
        state.terminal_resume.set(None);
        [
            state.fast_events.take(),
            state.resize_events.take(),
            state.before_blocking.take(),
            state.events.take(),
        ]
    });
    queues.into_iter().flatten().for_each(Queue::free);
    drop(DEFERRED.take());
    reovim_base::redraw_coalesce::reset();
    result
}

fn purge_live(lp: MainLoop) {
    // What a call owns goes without the lock.
    let never_run = core::mem::take(&mut scheduled().calls);
    drop(never_run);
    if let Some(fast) = lp.fast_events() {
        fast.purge();
    }
    drop(DEFERRED.take());
}

/// Starts the main loop, once, in the thread that runs the editor.
pub fn start_main_loop() {
    init_live();
}

/// Closes the main loop and tells whether all its handles went. With `wait` they get two seconds for that.
pub fn close_main_loop(wait: bool) -> bool {
    main_loop().is_none() || close_live(wait)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, PoisonError};

    /// The process has one main loop: the tests that start it take turns.
    static ONE_LOOP: Mutex<()> = Mutex::new(());

    #[test]
    fn poll_and_close_run_modes_and_timeout_match_contract() {
        assert_eq!(poll_run_mode(0), RunMode::NoWait);
        assert_eq!(poll_run_mode(-1), RunMode::Once);
        assert_eq!(poll_run_mode(50), RunMode::Once);
        assert_eq!(close_run_mode(false), RunMode::NoWait);
        assert_eq!(close_run_mode(true), RunMode::Default);
        assert!(!close_timed_out(1_999_999_999, 0));
        assert!(close_timed_out(2_000_000_000, 0));
    }

    #[test]
    fn the_loop_takes_the_calls_of_another_thread_and_ends() {
        let _turn = ONE_LOOP.lock().unwrap_or_else(PoisonError::into_inner);
        start_main_loop();
        let (done, waits) = std::sync::mpsc::channel();
        std::thread::spawn(move || schedule_fast(move || done.send(()).unwrap()))
            .join()
            .unwrap();
        assert!(!poll_main_loop(10_000));
        assert_eq!(waits.try_recv(), Ok(()));
        assert!(poll_main_loop(1));
        assert!(close_main_loop(true));
        assert!(main_events().is_none());
        assert!(close_main_loop(true));
    }

    #[test]
    fn terminal_resume_runs_across_every_wait_loop_without_serving_main_events() {
        thread_local! {
            static CALLS: Cell<u32> = const { Cell::new(0) };
            static REMAINING: Cell<u32> = const { Cell::new(0) };
            static MAIN_RAN: Cell<u32> = const { Cell::new(0) };
        }
        fn resume_step() {
            CALLS.set(CALLS.get() + 1);
            let left = REMAINING.get().saturating_sub(1);
            REMAINING.set(left);
            if left > 0 {
                schedule_terminal_resume(resume_step);
            }
        }

        let _turn = ONE_LOOP.lock().unwrap_or_else(PoisonError::into_inner);
        start_main_loop();
        CALLS.set(0);
        MAIN_RAN.set(0);

        // Leave an event unserved in `main_events()` to verify non-main-queue waits still resume
        // paused PTYs without touching `main_events()`.
        queue(|| MAIN_RAN.set(MAIN_RAN.get() + 1));

        // 1. `jobwait` / `system()` wait pattern (`poll_live` with a long timeout):
        // must not block for 10s, must resume across multiple turns, and must not drain main_events.
        let lp = main_loop().expect("main loop is live");
        REMAINING.set(2);
        schedule_terminal_resume(resume_step);
        // `poll_due()` (breakcheck) must leave `terminal_resume` for wait polls.
        let _ = poll_due();
        assert_eq!(CALLS.get(), 0);
        assert!(!poll_live(lp, 10_000));
        assert_eq!(CALLS.get(), 1);
        assert!(!poll_live(lp, 10_000));
        assert_eq!(CALLS.get(), 2);
        assert_eq!(MAIN_RAN.get(), 0);

        // 2. `rpcrequest` / hit-enter wait pattern (`poll_main_loop(-1)` with infinite timeout):
        REMAINING.set(2);
        schedule_terminal_resume(resume_step);
        assert!(!poll_main_loop(-1));
        assert_eq!(CALLS.get(), 3);
        assert!(!poll_main_loop(-1));
        assert_eq!(CALLS.get(), 4);
        assert_eq!(MAIN_RAN.get(), 0);

        // 3. `vim.wait(..., fast_only = true)` pattern (`run_fast_or_poll` with long timeout):
        REMAINING.set(1);
        schedule_terminal_resume(resume_step);
        run_fast_or_poll(10_000);
        assert_eq!(CALLS.get(), 5);
        assert_eq!(MAIN_RAN.get(), 0);

        // 4. `:sleep` pattern (`run_or_poll` drains main_events then polls & resumes):
        REMAINING.set(1);
        schedule_terminal_resume(resume_step);
        run_or_poll(10_000); // drains the queued main event
        assert_eq!(MAIN_RAN.get(), 1);
        run_or_poll(10_000); // main_events is empty -> polls & runs resume_step without blocking 10s
        assert_eq!(CALLS.get(), 6);

        // 5. `clear_terminal_resume()` cancels pending resume so timeout expires cleanly (no spin).
        REMAINING.set(3);
        schedule_terminal_resume(resume_step);
        clear_terminal_resume();
        assert!(poll_main_loop(1));
        assert_eq!(CALLS.get(), 6);

        assert!(close_main_loop(true));
    }
}
