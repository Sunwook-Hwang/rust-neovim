//! Loop scheduling and shutdown own their queue transitions in Rust.
use super::{multiqueue as q, runtime};
pub use crate::options::load as read;
use crate::runtime_rs::uv::{legacy, os};
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    mem::{MaybeUninit, offset_of},
    ptr,
};
pub unsafe fn write<T>(base: *mut c_void, offset: usize, value: T) {
    // SAFETY: Caller guarantees `base` is valid and `offset` holds a writable `T`.
    unsafe { ptr::write(base.byte_add(offset).cast::<T>(), value) }
}

#[repr(C)]
pub(crate) struct EventLoop {
    uv: UnsafeCell<[MaybeUninit<u8>; runtime::LOOP_EVENTS]>,
    pub(crate) events: Cell<*mut q::Queue>,
    pub(crate) thread_events: Cell<*mut q::Queue>,
    pub(crate) fast_events: Cell<*mut q::Queue>,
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
    mutex: UnsafeCell<[MaybeUninit<u8>; runtime::RECURSIVE - runtime::MUTEX]>,
    pub(crate) recursive: Cell<i32>,
    pub(crate) closing: Cell<bool>,
}

const _: () = {
    assert!(offset_of!(EventLoop, events) == runtime::LOOP_EVENTS);
    assert!(offset_of!(EventLoop, thread_events) == runtime::LOOP_THREAD_EVENTS);
    assert!(offset_of!(EventLoop, fast_events) == runtime::LOOP_FAST_EVENTS);
    assert!(offset_of!(EventLoop, children_watcher) == runtime::CHILDREN_WATCHER);
    assert!(offset_of!(EventLoop, children_kill_timer) == runtime::CHILDREN_KILL_TIMER);
    assert!(offset_of!(EventLoop, poll_timer) == runtime::POLL_TIMER);
    assert!(offset_of!(EventLoop, exit_delay_timer) == runtime::EXIT_DELAY_TIMER);
    assert!(offset_of!(EventLoop, async_handle) == runtime::ASYNC_HANDLE);
    assert!(offset_of!(EventLoop, mutex) == runtime::MUTEX);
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
    fn mutex_ptr(self) -> *mut c_void {
        self.raw().mutex.get().cast()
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
    pub(crate) fn events(self) -> *mut q::Queue {
        self.raw().events.get()
    }

    #[inline(always)]
    pub(crate) fn thread_events(self) -> *mut q::Queue {
        self.raw().thread_events.get()
    }

    #[inline(always)]
    pub(crate) fn fast_events(self) -> *mut q::Queue {
        self.raw().fast_events.get()
    }

    pub(crate) fn has_no_events(self) -> bool {
        // SAFETY: The queue lives as long as the loop.
        unsafe { q::reovim_multiqueue_empty(self.events()) }
    }

    /// Runs the waiting events of the loop and tells whether there were any.
    pub(crate) fn run_events(self) -> bool {
        if self.has_no_events() {
            return false;
        }
        // SAFETY: The queue lives as long as the loop.
        unsafe {
            q::reovim_multiqueue_process_events(self.events());
        }
        true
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

pub(crate) fn handle_loop_wakeup() {
    let Some(lp) = main_loop() else {
        return;
    };
    let mutex = lp.mutex_ptr();
    // SAFETY: The loop is live, and its mutex guards `thread_events`.
    unsafe {
        os::mutex_lock(mutex);
        q::reovim_multiqueue_move_events(lp.fast_events(), lp.thread_events());
        os::mutex_unlock(mutex);
    }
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
    // SAFETY: `lp` is live writable `Loop` storage being initialized on the main thread.
    unsafe {
        let uv = legacy::raw_loop(lp.as_ptr());
        legacy::init_loop(uv);
        legacy::set_loop_owner(uv, lp.as_ptr());
        let events = q::reovim_multiqueue_new(Some(entry_loop_on_put), lp.as_ptr());
        raw.events.set(events);
        raw.fast_events.set(q::reovim_multiqueue_new_child(events));
        raw.thread_events
            .set(q::reovim_multiqueue_new(None, ptr::null_mut()));
        os::mutex_init(lp.mutex_ptr());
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
    mark_poll_timer(lp.poll_timer_ptr().addr(), false);
    crate::runtime_rs::uv::attach_if_main(lp.as_ptr());
}
use core::sync::atomic::{AtomicUsize, Ordering};
use reovim_base::own_work;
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
    // SAFETY: `lp` owns its `LOOP_FAST_EVENTS` queue on the event loop thread.
    let had_events = unsafe {
        let had_events = !q::reovim_multiqueue_empty(lp.fast_events());
        q::reovim_multiqueue_process_events(lp.fast_events());
        had_events
    };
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
        .filter(|lp| !lp.fast_events().is_null())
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
    if let Some(lp) = main_loop() {
        // SAFETY: The queue lives as long as the loop.
        unsafe {
            if !q::reovim_multiqueue_empty(lp.fast_events()) {
                q::reovim_multiqueue_process_events(lp.fast_events());
                return;
            }
        }
        poll_live(lp, ms);
    }
}

/// True from the moment the main loop begins to close.
pub fn main_loop_is_closing() -> bool {
    main_loop().is_some_and(|lp| lp.raw().closing.get())
}

/// How many events other threads scheduled that the main loop did not take over yet.
pub fn scheduled_events() -> usize {
    main_loop().map_or(0, size_live)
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

fn schedule_fast_live(lp: LiveEventLoop<'_>, event: q::Event) {
    own_work::done();
    let mutex = lp.mutex_ptr();
    // SAFETY: `lp` is a live initialized `Loop`; `MUTEX` guards `LOOP_THREAD_EVENTS`.
    unsafe {
        os::mutex_lock(mutex);
        q::reovim_multiqueue_put_event(lp.thread_events(), event);
        legacy::wake_loop(lp.async_handle_ptr());
        os::mutex_unlock(mutex);
    }
}

/// Runs the call of an [`event_once`].
///
/// # Safety
/// `argv[0]` is the call that `event_once::<F>` boxed, and it did not run yet.
unsafe extern "C" fn run_once<F: FnOnce()>(argv: *mut *mut c_void) {
    // SAFETY: As above.
    let call = unsafe { Box::from_raw((*argv).cast::<F>()) };
    call();
}

/// An event that runs `call` and owns it: of all its copies only one may go into a queue.
fn event_once<F: FnOnce() + 'static>(call: F) -> q::Event {
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = Box::into_raw(Box::new(call)).cast();
    q::Event {
        handler: Some(run_once::<F>),
        argv,
    }
}

/// Runs `call` from the events of the main loop.
pub fn queue(call: impl FnOnce() + 'static) {
    if let Some(lp) = main_loop() {
        // SAFETY: The queue of the loop is live, and the event is put once.
        unsafe { q::reovim_multiqueue_put_event(lp.events(), event_once(call)) };
    }
}

/// Runs `call` from the fast events of the main loop.
pub fn queue_fast(call: impl FnOnce() + 'static) {
    if let Some(lp) = main_loop() {
        // SAFETY: The queue of the loop is live, and the event is put once.
        unsafe { q::reovim_multiqueue_put_event(lp.fast_events(), event_once(call)) };
    }
}

/// Wakes the main loop, which then puts `call` behind its events. Any thread may do this.
pub fn defer(call: impl FnOnce() + Send + 'static) {
    if let Some(lp) = main_loop() {
        schedule_fast_live(lp, event_once(move || queue(call)));
    }
}

fn schedule_deferred_live(lp: LiveEventLoop<'_>, event: q::Event) {
    schedule_fast_live(
        lp,
        event_once(move || {
            if let Some(lp) = main_loop() {
                // SAFETY: The queue of the loop is live; the caller vouches for the event, which is put once.
                unsafe { q::reovim_multiqueue_put_event(lp.events(), event) };
            }
        }),
    );
}

fn on_put_live(lp: LiveEventLoop<'_>) {
    if lp.recursive() != 0 {
        // SAFETY: `lp` is a live initialized `Loop` currently inside `uv_run`.
        unsafe { legacy::stop_loop(legacy::raw_loop(lp.as_ptr())) };
    }
}

fn close_live(lp: LiveEventLoop<'_>, wait: bool) -> bool {
    let mut result = true;
    lp.raw().closing.set(true);
    crate::runtime_rs::uv::close_if_main(lp.as_ptr());
    // SAFETY: Caller owns teardown of a live initialized `Loop` on its owner thread.
    unsafe {
        os::mutex_destroy(lp.mutex_ptr());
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
        for queue in [lp.fast_events(), lp.thread_events(), lp.events()] {
            q::reovim_multiqueue_free(queue);
        }
    }
    // From here on there is no main loop, see `main_loop`.
    let raw = lp.raw();
    for queue in [&raw.fast_events, &raw.thread_events, &raw.events] {
        queue.set(ptr::null_mut());
    }
    result
}

fn purge_live(lp: LiveEventLoop<'_>) {
    let mutex = lp.mutex_ptr();
    // SAFETY: `lp` is a live initialized `Loop`; `MUTEX` guards queue purges.
    unsafe {
        os::mutex_lock(mutex);
        for queue in [lp.thread_events(), lp.fast_events()] {
            q::reovim_multiqueue_purge_events(queue);
        }
        os::mutex_unlock(mutex);
    }
}

fn size_live(lp: LiveEventLoop<'_>) -> usize {
    let mutex = lp.mutex_ptr();
    // SAFETY: `lp` is a live initialized `Loop`; `MUTEX` guards `LOOP_THREAD_EVENTS`.
    unsafe {
        os::mutex_lock(mutex);
        let result = q::reovim_multiqueue_size(lp.thread_events());
        os::mutex_unlock(mutex);
        result
    }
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
    (on_put $c_name:literal, $entry:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (_queue: *mut q::Queue, data: *mut c_void) -> (), {
            // SAFETY: `data` is the live `Loop` registered as the multiqueue's `on_put` owner.
            if let Some(lp) = unsafe { LiveEventLoop::from_raw(data) } {
                $kernel(lp);
            }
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
export!(void "loop_schedule_fast", entry_loop_schedule_fast, reovim_event_loop_loop_schedule_fast, schedule_fast_live, (event: q::Event));
export!(void "loop_schedule_deferred", entry_loop_schedule_deferred, schedule_deferred_live, (event: q::Event));
export!(on_put "loop_on_put", entry_loop_on_put, on_put_live);
export!(entry "loop_close", entry_loop_close, reovim_event_loop_loop_close, close_live, (wait: bool) -> bool, true);
export!(void "loop_purge", entry_loop_purge, reovim_event_loop_loop_purge, purge_live, ());
export!(entry "loop_size", entry_loop_size, reovim_event_loop_loop_size, size_live, () -> usize, 0);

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
            offset_of!(EventLoop, thread_events),
            runtime::LOOP_THREAD_EVENTS
        );
        assert_eq!(
            offset_of!(EventLoop, fast_events),
            runtime::LOOP_FAST_EVENTS
        );
        assert_eq!(offset_of!(EventLoop, poll_timer), runtime::POLL_TIMER);
        assert_eq!(offset_of!(EventLoop, mutex), runtime::MUTEX);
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
