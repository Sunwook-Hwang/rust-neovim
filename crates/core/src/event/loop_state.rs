//! Loop scheduling and shutdown own their queue transitions in Rust.
use super::{
    multiqueue::{Event, Queue},
    runtime,
};
pub use crate::options::load as read;
use crate::runtime_rs::uv::{legacy, os};
use core::{
    cell::{Cell, RefCell, UnsafeCell},
    ffi::c_void,
    mem::{MaybeUninit, offset_of},
    ptr,
};
use std::collections::VecDeque;
pub unsafe fn write<T>(base: *mut c_void, offset: usize, value: T) {
    // SAFETY: Caller guarantees `base` is valid and `offset` holds a writable `T`.
    unsafe { ptr::write(base.byte_add(offset).cast::<T>(), value) }
}

#[repr(C)]
pub(crate) struct EventLoop {
    uv: UnsafeCell<[MaybeUninit<u8>; runtime::LOOP_EVENTS]>,
    pub(crate) events: Cell<Option<Queue>>,
    // Neovim keeps the events of other threads here, see `SCHEDULED`.
    _thread_events: usize,
    pub(crate) fast_events: Cell<Option<Queue>>,
    // Neovim keeps the list of the child processes here, see `proc::CHILDREN`.
    _children: [usize; 3],
    children_watcher:
        UnsafeCell<[MaybeUninit<u8>; runtime::CHILDREN_KILL_TIMER - runtime::CHILDREN_WATCHER]>,
    children_kill_timer:
        UnsafeCell<[MaybeUninit<u8>; runtime::POLL_TIMER - runtime::CHILDREN_KILL_TIMER]>,
    poll_timer: UnsafeCell<[MaybeUninit<u8>; runtime::EXIT_DELAY_TIMER - runtime::POLL_TIMER]>,
    exit_delay_timer:
        UnsafeCell<[MaybeUninit<u8>; runtime::ASYNC_HANDLE - runtime::EXIT_DELAY_TIMER]>,
    async_handle: UnsafeCell<[MaybeUninit<u8>; runtime::MUTEX - runtime::ASYNC_HANDLE]>,
    // The mutex of the events of other threads.
    _mutex: [MaybeUninit<u8>; runtime::RECURSIVE - runtime::MUTEX],
    pub(crate) recursive: Cell<i32>,
    pub(crate) closing: Cell<bool>,
}

const _: () = {
    assert!(offset_of!(EventLoop, events) == runtime::LOOP_EVENTS);
    assert!(offset_of!(EventLoop, fast_events) == runtime::LOOP_FAST_EVENTS);
    assert!(offset_of!(EventLoop, children_watcher) == runtime::CHILDREN_WATCHER);
    assert!(offset_of!(EventLoop, children_kill_timer) == runtime::CHILDREN_KILL_TIMER);
    assert!(offset_of!(EventLoop, poll_timer) == runtime::POLL_TIMER);
    assert!(offset_of!(EventLoop, exit_delay_timer) == runtime::EXIT_DELAY_TIMER);
    assert!(offset_of!(EventLoop, async_handle) == runtime::ASYNC_HANDLE);
    assert!(offset_of!(EventLoop, recursive) == runtime::RECURSIVE);
    assert!(offset_of!(EventLoop, closing) == runtime::CLOSING);
    assert!(core::mem::size_of::<EventLoop>() == 1928);
};

mod sealed {
    use super::EventLoop;
    use core::{ffi::c_void, ptr::NonNull};

    /// Borrowed typed handle over a live native `Loop` (`event/loop.h`).
    #[derive(Clone, Copy)]
    pub(crate) struct LiveEventLoop<'a> {
        inner: &'a EventLoop,
    }

    impl<'a> LiveEventLoop<'a> {
        /// Wraps a non-null raw `Loop*` at an FFI boundary.
        ///
        /// # Safety
        /// If non-null, `ptr` must point to a live `Loop` for lifetime `'a`.
        #[inline(always)]
        pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
            NonNull::new(ptr.cast::<EventLoop>()).map(|p| Self {
                // SAFETY: Caller guarantees `ptr` points to a live `EventLoop` for `'a`.
                inner: unsafe { &*p.as_ptr() },
            })
        }

        #[inline(always)]
        pub(crate) const fn raw(self) -> &'a EventLoop {
            self.inner
        }
    }
}
pub(crate) use sealed::LiveEventLoop;

impl<'a> LiveEventLoop<'a> {
    #[inline(always)]
    pub(crate) fn as_ptr(self) -> *mut c_void {
        ptr::from_ref(self.raw()).cast_mut().cast()
    }

    #[inline(always)]
    fn async_handle_ptr(self) -> *mut c_void {
        self.raw().async_handle.get().cast()
    }

    #[inline(always)]
    fn poll_timer_ptr(self) -> *mut c_void {
        self.raw().poll_timer.get().cast()
    }

    #[inline(always)]
    fn children_watcher_ptr(self) -> *mut c_void {
        self.raw().children_watcher.get().cast()
    }

    #[inline(always)]
    fn children_kill_timer_ptr(self) -> *mut c_void {
        self.raw().children_kill_timer.get().cast()
    }

    #[inline(always)]
    fn exit_delay_timer_ptr(self) -> *mut c_void {
        self.raw().exit_delay_timer.get().cast()
    }

    #[inline(always)]
    pub(crate) fn events(self) -> Option<Queue> {
        self.raw().events.get()
    }

    #[inline(always)]
    pub(crate) fn fast_events(self) -> Option<Queue> {
        self.raw().fast_events.get()
    }

    /// Runs the waiting events of the loop and tells whether there were any.
    pub(crate) fn run_events(self) -> bool {
        run_waiting(self.events())
    }

    /// Looks after the stopped children in two seconds.
    pub(crate) fn start_children_kill_timer(self) {
        // SAFETY: `loop_init` initialized the timer and `loop_close` closes it.
        unsafe {
            legacy::start_timer(
                self.children_kill_timer_ptr(),
                legacy::process_kill_timer,
                2000,
                0,
            );
        }
    }

    /// Calls `proc::handle_process_exit_delay` in the next turn of the loop.
    pub(crate) fn start_exit_delay_timer(self) {
        // SAFETY: As for the timer of the children.
        unsafe {
            legacy::start_timer(
                self.exit_delay_timer_ptr(),
                legacy::process_exit_delay,
                0,
                0,
            );
        }
    }

    #[inline(always)]
    pub(crate) fn recursive(self) -> i32 {
        self.raw().recursive.get()
    }

    #[inline(always)]
    pub(crate) fn set_recursive(self, value: i32) {
        self.raw().recursive.set(value);
    }
}

/// Pure Safe Rust selection of `uv_run` mode for `poll_uv`.
#[inline]
const fn poll_run_mode(ms: i64) -> i32 {
    if ms == 0 {
        runtime::RUN_NOWAIT
    } else {
        runtime::RUN_ONCE
    }
}

/// Pure Safe Rust selection of `uv_run` mode during `loop_close`.
#[inline]
const fn close_run_mode(didstop: bool) -> i32 {
    if didstop {
        runtime::RUN_DEFAULT
    } else {
        runtime::RUN_NOWAIT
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
    /// Whether the handle lives that wakes the loop.
    open: bool,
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
    calls: Vec::new(),
});

fn scheduled() -> MutexGuard<'static, Scheduled> {
    SCHEDULED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn handle_loop_wakeup() {
    let Some(fast) = main_loop().and_then(LiveEventLoop::fast_events) else {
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
thread_local! {
    static POLL_TIMERS: core::cell::RefCell<std::collections::HashMap<usize, bool>> =
        core::cell::RefCell::new(std::collections::HashMap::new());
}

fn mark_poll_timer(key: usize, expired: bool) {
    POLL_TIMERS.with(|timers| {
        timers.borrow_mut().insert(key, expired);
    });
}

fn is_poll_timer_expired(key: usize) -> bool {
    POLL_TIMERS.with(|timers| timers.borrow().get(&key).copied().unwrap_or(false))
}

fn remove_poll_timer(key: usize) {
    POLL_TIMERS.with(|timers| {
        timers.borrow_mut().remove(&key);
    });
}

pub(crate) fn handle_loop_poll_timeout(handle: *mut c_void) {
    mark_poll_timer(handle.addr(), true);
}
pub(crate) fn handle_loop_poll_timer_closed(handle: *mut c_void) {
    remove_poll_timer(handle.addr());
}
pub(crate) unsafe fn handle_loop_close_walk(handle: *mut c_void, _data: *mut c_void) {
    // SAFETY: Invoked by `uv_walk` during shutdown for each live handle on the loop.
    unsafe {
        if legacy::handle_is_closing(handle) == 0 {
            legacy::close_handle(handle, None);
        }
    }
}
fn init_live(lp: LiveEventLoop<'_>, _data: *mut c_void) {
    let raw = lp.raw();
    raw.recursive.set(0);
    raw.closing.set(false);
    let events = Queue::root(Some(on_put));
    raw.events.set(Some(events));
    raw.fast_events.set(Some(events.child()));
    RESIZE_EVENTS.set(Some(events.child()));
    BEFORE_BLOCKING.set(Some(events.child()));
    // SAFETY: `lp` is live writable `Loop` storage being initialized on the main thread.
    unsafe {
        let uv = legacy::raw_loop(lp.as_ptr());
        legacy::init_loop(uv);
        legacy::set_loop_owner(uv, lp.as_ptr());
        legacy::init_wakeup(uv, lp.async_handle_ptr(), legacy::loop_wakeup);
        legacy::init_signal(uv, lp.children_watcher_ptr());
        for timer in [
            lp.children_kill_timer_ptr(),
            lp.poll_timer_ptr(),
            lp.exit_delay_timer_ptr(),
        ] {
            legacy::init_timer(uv, timer);
        }
    }
    scheduled().open = true;
    mark_poll_timer(lp.poll_timer_ptr().addr(), false);
    crate::runtime_rs::uv::attach_if_main(lp.as_ptr());
}
use core::sync::atomic::{AtomicUsize, Ordering};
use reovim_base::own_work;
use std::sync::{Mutex, MutexGuard, PoisonError};
#[cfg(target_os = "macos")]
use std::{fs::File, mem::ManuallyDrop, os::fd::FromRawFd as _};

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

/// Whether the kernel queue `queue` can hold an event. Darwin gives the number of the events that wait in a kqueue as
/// its size, in 0.15 us; `kevent` takes 11 us to answer that there is none, and would take a waiting event away.
#[cfg(target_os = "macos")]
fn event_waits(queue: &File) -> bool {
    queue.metadata().map_or(true, |stat| stat.len() != 0)
}

/// How a poll of the loop ended.
enum Polled {
    /// The loop turned, or an event of its own queue ran.
    Turned { expired: bool },
    /// Nothing was due, so that the turn was left out.
    NothingDue(NothingDue),
}

/// Polls the loop. With `may_know`, an answer of the kernel that still counts is enough, see `own_work`.
fn poll_uv(lp: LiveEventLoop<'_>, ms: i64, may_know: bool) -> Polled {
    let recursive = lp.recursive();
    lp.set_recursive(recursive.wrapping_add(1));
    if recursive != 0 {
        std::process::abort();
    }
    let timer = lp.poll_timer_ptr();
    let timer_key = timer.addr();
    // The timer runs only for a wait with an end: a poll before a key does not look it up.
    let timed = ms > 0;
    if timed {
        mark_poll_timer(timer_key, false);
    }
    let mode = poll_run_mode(ms);
    // SAFETY: `lp` is a live initialized `Loop` polled non-recursively on its owner thread.
    unsafe {
        if timed {
            legacy::start_timer(timer, legacy::loop_poll_timeout, ms as u64, ms as u64);
        }
        let uv = legacy::raw_loop(lp.as_ptr());
        #[cfg(target_os = "macos")]
        if ms == 0 && TURNS_ARE_SEEN.load(Ordering::Relaxed) == 0 {
            // Before a key mostly nothing is due, and then a turn of the loop does nothing. 0 is for a timer that is
            // due, an idle or closing handle, a callback that waits and a descriptor that the kernel does not watch yet.
            legacy::update_time(uv);
            if legacy::due_in(uv) != 0 {
                let now = legacy::loop_time(uv);
                if may_know && own_work::none_since(now) {
                    lp.set_recursive(recursive);
                    return Polled::NothingDue(NothingDue { from_kernel: false });
                }
                // Asked once, of a queue with an event in it: does this kernel count?
                static COUNTS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
                // Only looked at: the loop keeps it.
                let queue = ManuallyDrop::new(File::from_raw_fd(legacy::kernel_queue(uv)));
                let counts = *COUNTS.get_or_init(|| {
                    legacy::wake_loop(lp.async_handle_ptr());
                    event_waits(&queue)
                });
                if counts && !event_waits(&queue) {
                    lp.set_recursive(recursive);
                    own_work::kernel_had_none(now);
                    return Polled::NothingDue(NothingDue { from_kernel: true });
                }
            }
        }
        legacy::run_loop(uv, mode);
        own_work::done();
        if timed {
            legacy::stop_timer(timer);
        }
    }
    let expired = timed && is_poll_timer_expired(timer_key);
    lp.set_recursive(lp.recursive().wrapping_sub(1));
    Polled::Turned { expired }
}

fn poll_and_run(lp: LiveEventLoop<'_>, ms: i64, may_know: bool) -> Polled {
    let polled = poll_uv(lp, ms, may_know);
    let had_events = run_waiting(lp.fast_events());
    match polled {
        Polled::NothingDue(_) if had_events => Polled::Turned { expired: false },
        polled => polled,
    }
}

pub(crate) fn poll_live(lp: LiveEventLoop<'_>, ms: i64) -> bool {
    matches!(
        poll_and_run(lp, ms, false),
        Polled::Turned { expired: true }
    )
}

/// The editor's main loop, the only one there is; `None` before `loop_init` and after `loop_close`.
pub(crate) fn main_loop() -> Option<LiveEventLoop<'static>> {
    // SAFETY: The main loop is a static, so its storage is live and zeroed before `loop_init`.
    unsafe { LiveEventLoop::from_raw(crate::startup::globals_retired::main_loop.get().cast()) }
        .filter(|lp| lp.fast_events().is_some())
}

thread_local! {
    static RESIZE_EVENTS: Cell<Option<Queue>> = const { Cell::new(None) };
    static BEFORE_BLOCKING: Cell<Option<Queue>> = const { Cell::new(None) };
}

/// The queue of the main loop; `None` before `loop_init` and after `loop_close`.
#[inline]
pub fn main_events() -> Option<Queue> {
    main_loop().and_then(LiveEventLoop::events)
}

/// The queue that every poll of the main loop empties.
#[inline]
pub fn fast_events() -> Option<Queue> {
    main_loop().and_then(LiveEventLoop::fast_events)
}

/// A child of [`main_events`] for a new size of the screen, which the more-prompt handles too.
#[inline]
pub fn resize_events() -> Option<Queue> {
    RESIZE_EVENTS.get()
}

/// A child of [`main_events`] that is emptied before the editor blocks for a key.
#[inline]
pub fn before_blocking() -> Option<Queue> {
    BEFORE_BLOCKING.get()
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
    main_loop().is_some_and(|lp| lp.raw().closing.get())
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
    match poll_and_run(main_loop()?, 0, true) {
        Polled::NothingDue(due) => Some(due),
        Polled::Turned { .. } => None,
    }
}

/// Wakes the main loop, which then runs `call`. Any thread may do this.
pub fn schedule_fast(call: impl FnOnce() + Send + 'static) {
    schedule(Turn::Fast, Box::new(call));
}

fn schedule(turn: Turn, call: Box<dyn FnOnce() + Send>) {
    own_work::done();
    let mut scheduled = scheduled();
    if scheduled.open
        && let Some(lp) = main_loop()
    {
        scheduled.calls.push((turn, call));
        // SAFETY: The handle lives while `open` is set, which the lock keeps.
        unsafe { legacy::wake_loop(lp.async_handle_ptr()) };
    }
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
        // SAFETY: `lp` is a live initialized `Loop` currently inside `uv_run`.
        unsafe { legacy::stop_loop(legacy::raw_loop(lp.as_ptr())) };
    }
}

fn close_live(lp: LiveEventLoop<'_>, wait: bool) -> bool {
    let mut result = true;
    lp.raw().closing.set(true);
    let never_run = {
        let mut scheduled = scheduled();
        scheduled.open = false;
        core::mem::take(&mut scheduled.calls)
    };
    drop(never_run);
    crate::runtime_rs::uv::close_if_main(lp.as_ptr());
    // SAFETY: Caller owns teardown of a live initialized `Loop` on its owner thread.
    unsafe {
        for handle in [lp.children_watcher_ptr(), lp.children_kill_timer_ptr()] {
            legacy::close_handle(handle, None);
        }
        legacy::close_handle(lp.poll_timer_ptr(), Some(legacy::loop_poll_timer_closed));
        for handle in [lp.exit_delay_timer_ptr(), lp.async_handle_ptr()] {
            legacy::close_handle(handle, None);
        }
        let start = if wait { os::hrtime_ns() } else { 0 };
        let mut didstop = false;
        let uv = legacy::raw_loop(lp.as_ptr());
        loop {
            legacy::run_loop(uv, close_run_mode(didstop));
            if legacy::close_loop(uv) != runtime::BUSY || !wait {
                break;
            }
            if close_timed_out(os::hrtime_ns(), start) {
                result = false;
                super::libuv_proc::retired::reovim_event_loop_report_hang(lp);
                break;
            }
            if !didstop {
                legacy::stop_loop(uv);
                legacy::walk_handles(uv, legacy::loop_close_walk, ptr::null_mut());
                didstop = true;
            }
        }
    }
    let raw = lp.raw();
    // From here on there is no main loop, see `main_loop`.
    let fast = raw.fast_events.take();
    let events = raw.events.take();
    let queues = [fast, RESIZE_EVENTS.take(), BEFORE_BLOCKING.take(), events];
    queues.into_iter().flatten().for_each(Queue::free);
    drop(DEFERRED.take());
    result
}

fn purge_live(lp: LiveEventLoop<'_>) {
    // What a call owns goes without the lock.
    let never_run = core::mem::take(&mut scheduled().calls);
    drop(never_run);
    if let Some(fast) = lp.fast_events() {
        fast.purge();
    }
    drop(DEFERRED.take());
}

macro_rules! export {
    (void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(void $c_name, $entry, $kernel, ($($arg: $ty),*));
        pub use $entry as $helper;
    };
    (void $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(entry $c_name, $entry, $kernel, ($($arg: $ty),*) -> (), ());
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $default:expr) => {
        export!(entry $c_name, $entry, $kernel, ($($arg: $ty),*) -> $ret, $default);
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $default:expr) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void $(, $arg: $ty)*) -> $ret, {
            // SAFETY: Caller upholds the `# Safety` contract for this event loop entry point.
            let Some(lp) = (unsafe { LiveEventLoop::from_raw(loop_) }) else {
                return $default;
            };
            $kernel(lp $(, $arg)*)
        });
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C event loop entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
export!(void "loop_init", entry_loop_init, reovim_event_loop_loop_init, init_live, (data: *mut c_void));
export!(entry "loop_poll_events", entry_loop_poll_events, reovim_event_loop_loop_poll_events, poll_live, (ms: i64) -> bool, false);

export!(entry "loop_close", entry_loop_close, reovim_event_loop_loop_close, close_live, (wait: bool) -> bool, true);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poll_and_close_run_modes_and_timeout_match_contract() {
        assert_eq!(poll_run_mode(0), runtime::RUN_NOWAIT);
        assert_eq!(poll_run_mode(-1), runtime::RUN_ONCE);
        assert_eq!(poll_run_mode(50), runtime::RUN_ONCE);
        assert_eq!(close_run_mode(false), runtime::RUN_NOWAIT);
        assert_eq!(close_run_mode(true), runtime::RUN_DEFAULT);
        assert!(!close_timed_out(1_999_999_999, 0));
        assert!(close_timed_out(2_000_000_000, 0));
    }

    #[test]
    fn event_loop_layout_and_poll_timer_tracking_match_contract() {
        assert_eq!(core::mem::size_of::<EventLoop>(), 1928);
        assert_eq!(offset_of!(EventLoop, events), runtime::LOOP_EVENTS);
        assert_eq!(
            offset_of!(EventLoop, fast_events),
            runtime::LOOP_FAST_EVENTS
        );
        assert_eq!(offset_of!(EventLoop, poll_timer), runtime::POLL_TIMER);
        assert_eq!(offset_of!(EventLoop, recursive), runtime::RECURSIVE);
        assert_eq!(offset_of!(EventLoop, closing), runtime::CLOSING);

        let key = 0x1234_usize;
        remove_poll_timer(key);
        assert!(!is_poll_timer_expired(key));
        mark_poll_timer(key, false);
        assert!(!is_poll_timer_expired(key));
        mark_poll_timer(key, true);
        assert!(is_poll_timer_expired(key));
        remove_poll_timer(key);
        assert!(!is_poll_timer_expired(key));
    }
}
