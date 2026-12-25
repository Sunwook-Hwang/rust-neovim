//! Loop scheduling and shutdown own their queue transitions in Rust.
use super::{multiqueue as q, runtime};
use crate::allocation::reovim_xfree;
pub use crate::options::load as read;
use crate::runtime_rs::uv::{legacy, os};
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    mem::{MaybeUninit, offset_of},
    ptr, slice,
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
    pub(crate) children_size: Cell<usize>,
    pub(crate) children_capacity: Cell<usize>,
    pub(crate) children_items: Cell<*mut *mut c_void>,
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
    assert!(offset_of!(EventLoop, children_size) == runtime::CHILDREN_SIZE);
    assert!(offset_of!(EventLoop, children_capacity) == runtime::CHILDREN_CAPACITY);
    assert!(offset_of!(EventLoop, children_items) == runtime::CHILDREN_ITEMS);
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
    pub(crate) fn field_ptr(self, offset: usize) -> *mut c_void {
        self.as_ptr().wrapping_byte_add(offset)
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
    pub(crate) fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveEventLoop<'a>` guarantees `self` is a live `Loop` with valid field `offset`.
        unsafe { read(self.as_ptr(), offset) }
    }

    #[inline(always)]
    pub(crate) fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveEventLoop<'a>` guarantees `self` is a live `Loop` with writable field `offset`.
        unsafe { write(self.as_ptr(), offset, value) }
    }

    #[inline(always)]
    pub(crate) fn recursive(self) -> i32 {
        self.raw().recursive.get()
    }

    #[inline(always)]
    pub(crate) fn set_recursive(self, value: i32) {
        self.raw().recursive.set(value);
    }

    #[inline(always)]
    pub(crate) fn queue(self, offset: usize) -> *mut q::Queue {
        self.read_field(offset)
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

pub(crate) unsafe fn handle_loop_wakeup(handle: *mut c_void) {
    // SAFETY: Invoked by libuv async wakeup on the event loop thread with a live `Loop` owner.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(legacy::handle_loop_owner(handle)) else {
            return;
        };
        let mutex = lp.mutex_ptr();
        os::mutex_lock(mutex);
        q::reovim_multiqueue_move_events(
            lp.queue(runtime::LOOP_FAST_EVENTS),
            lp.queue(runtime::LOOP_THREAD_EVENTS),
        );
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
unsafe extern "C" fn deferred_native(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: Dispatched from `MultiQueue` with `argv[0] = Loop*` and `argv[1] = Box<q::Event>`.
    unsafe {
        let args = slice::from_raw_parts(argv, 2);
        let event = *Box::from_raw(args[1].cast::<q::Event>());
        let Some(lp) = LiveEventLoop::from_raw(args[0]) else {
            return;
        };
        q::reovim_multiqueue_put_event(lp.queue(runtime::LOOP_EVENTS), event);
    }
}
fn init_live(lp: LiveEventLoop<'_>, _data: *mut c_void) {
    lp.set_recursive(0);
    lp.write_field(runtime::CLOSING, false);
    lp.write_field(runtime::CHILDREN_SIZE, 0usize);
    lp.write_field(runtime::CHILDREN_CAPACITY, 0usize);
    lp.write_field(runtime::CHILDREN_ITEMS, ptr::null_mut::<c_void>());
    // SAFETY: `lp` is live writable `Loop` storage being initialized on the main thread.
    unsafe {
        let uv = legacy::raw_loop(lp.as_ptr());
        legacy::init_loop(uv);
        legacy::set_loop_owner(uv, lp.as_ptr());
        let events = q::reovim_multiqueue_new(Some(entry_loop_on_put), lp.as_ptr());
        lp.write_field(runtime::LOOP_EVENTS, events);
        lp.write_field(
            runtime::LOOP_FAST_EVENTS,
            q::reovim_multiqueue_new_child(events),
        );
        lp.write_field(
            runtime::LOOP_THREAD_EVENTS,
            q::reovim_multiqueue_new(None, ptr::null_mut()),
        );
        os::mutex_init(lp.mutex_ptr());
        legacy::init_wakeup(uv, lp.async_handle_ptr(), legacy::loop_wakeup);
        legacy::init_signal(uv, lp.field_ptr(runtime::CHILDREN_WATCHER));
        for offset in [
            runtime::CHILDREN_KILL_TIMER,
            runtime::POLL_TIMER,
            runtime::EXIT_DELAY_TIMER,
        ] {
            legacy::init_timer(uv, lp.field_ptr(offset));
        }
    }
    mark_poll_timer(lp.poll_timer_ptr().addr(), false);
    crate::runtime_rs::uv::attach_if_main(lp.as_ptr());
}
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Minimum interval between consecutive non-blocking (`ms == 0`) `os_breakcheck` / `inbuf_poll(0)`
/// kernel `kevent`/`epoll` polls when no cross-thread wakeup is pending (250 µs = 4,000 Hz).
const NOWAIT_POLL_COALESCE_NS: u64 = 250_000;

/// Monotonic nanosecond timestamp (`reovim_os_hrtime`) of the last `poll_uv` call (`0` = never).
static LAST_POLL_NS: AtomicU64 = AtomicU64::new(0);
/// Set whenever `schedule_fast` / `schedule_deferred` posts a cross-thread event so the next
/// non-blocking poll never gets coalesced.
static WAKE_PENDING: AtomicBool = AtomicBool::new(false);

#[inline]
pub(crate) fn should_skip_nowait_poll_at(now_ns: u64, last_ns: u64, wake_pending: bool) -> bool {
    if wake_pending || last_ns == 0 {
        return false;
    }
    now_ns.saturating_sub(last_ns) < NOWAIT_POLL_COALESCE_NS
}

/// Returns `true` if a non-blocking (`0 ms`) input/breakcheck poll can safely skip entering
/// `uv_run(UV_RUN_NOWAIT)` because we already polled within `NOWAIT_POLL_COALESCE_NS` and no
/// cross-thread wakeup has been scheduled since.
#[inline]
pub fn can_skip_nowait_poll(now_ns: u64) -> bool {
    should_skip_nowait_poll_at(
        now_ns,
        LAST_POLL_NS.load(Ordering::Relaxed),
        WAKE_PENDING.load(Ordering::Acquire),
    )
}

fn poll_uv(lp: LiveEventLoop<'_>, ms: i64) -> bool {
    let recursive = lp.recursive();
    lp.set_recursive(recursive.wrapping_add(1));
    if recursive != 0 {
        std::process::abort();
    }
    WAKE_PENDING.store(false, Ordering::Relaxed);
    let timer = lp.poll_timer_ptr();
    let timer_key = timer.addr();
    mark_poll_timer(timer_key, false);
    let mode = poll_run_mode(ms);
    // SAFETY: `lp` is a live initialized `Loop` polled non-recursively on its owner thread.
    unsafe {
        if ms > 0 {
            legacy::start_timer(timer, legacy::loop_poll_timeout, ms as u64, ms as u64);
        }
        legacy::run_loop(legacy::raw_loop(lp.as_ptr()), mode);
        LAST_POLL_NS.store(os::hrtime_ns(), Ordering::Relaxed);
        if ms > 0 {
            legacy::stop_timer(timer);
        }
    }
    let expired = is_poll_timer_expired(timer_key);
    lp.set_recursive(lp.recursive().wrapping_sub(1));
    expired
}

pub(crate) fn poll_live(lp: LiveEventLoop<'_>, ms: i64) -> bool {
    let expired = poll_uv(lp, ms);
    // SAFETY: `lp` owns its `LOOP_FAST_EVENTS` queue on the event loop thread.
    unsafe { q::reovim_multiqueue_process_events(lp.queue(runtime::LOOP_FAST_EVENTS)) };
    expired
}

/// Polls the editor's main loop for up to `ms` milliseconds (`-1`: until an event) and tells whether
/// the time ran out. A loop that `loop_init` has not set up yet has no events.
pub fn poll_main_loop(ms: i64) -> bool {
    // SAFETY: The main loop is a static, so its storage is live and zeroed before `loop_init`.
    unsafe { LiveEventLoop::from_raw(crate::startup::globals_retired::main_loop.get().cast()) }
        .filter(|lp| !lp.queue(runtime::LOOP_FAST_EVENTS).is_null())
        .is_some_and(|lp| poll_live(lp, ms))
}

fn schedule_fast_live(lp: LiveEventLoop<'_>, event: q::Event) {
    let mutex = lp.mutex_ptr();
    // SAFETY: `lp` is a live initialized `Loop`; `MUTEX` guards `LOOP_THREAD_EVENTS`.
    unsafe {
        os::mutex_lock(mutex);
        q::reovim_multiqueue_put_event(lp.queue(runtime::LOOP_THREAD_EVENTS), event);
        legacy::wake_loop(lp.async_handle_ptr());
        WAKE_PENDING.store(true, Ordering::Release);
        os::mutex_unlock(mutex);
    }
}

fn schedule_deferred_live(lp: LiveEventLoop<'_>, event: q::Event) {
    let eventp = Box::into_raw(Box::new(event));
    let mut argv = [ptr::null_mut(); 10];
    argv[0] = lp.as_ptr();
    argv[1] = eventp.cast();
    schedule_fast_live(
        lp,
        q::Event {
            handler: Some(deferred_native),
            argv,
        },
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
    lp.write_field(runtime::CLOSING, true);
    crate::runtime_rs::uv::close_if_main(lp.as_ptr());
    // SAFETY: Caller owns teardown of a live initialized `Loop` on its owner thread.
    unsafe {
        os::mutex_destroy(lp.mutex_ptr());
        for offset in [runtime::CHILDREN_WATCHER, runtime::CHILDREN_KILL_TIMER] {
            legacy::close_handle(lp.field_ptr(offset), None);
        }
        legacy::close_handle(lp.poll_timer_ptr(), Some(legacy::loop_poll_timer_closed));
        for offset in [runtime::EXIT_DELAY_TIMER, runtime::ASYNC_HANDLE] {
            legacy::close_handle(lp.field_ptr(offset), None);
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
                super::libuv_proc::retired::reovim_event_loop_report_hang(uv);
                break;
            }
            if !didstop {
                legacy::stop_loop(uv);
                legacy::walk_handles(uv, legacy::loop_close_walk, ptr::null_mut());
                didstop = true;
            }
        }
        for offset in [
            runtime::LOOP_FAST_EVENTS,
            runtime::LOOP_THREAD_EVENTS,
            runtime::LOOP_EVENTS,
        ] {
            q::reovim_multiqueue_free(lp.queue(offset));
        }
        reovim_xfree(lp.read_field(runtime::CHILDREN_ITEMS));
    }
    result
}

fn purge_live(lp: LiveEventLoop<'_>) {
    let mutex = lp.mutex_ptr();
    // SAFETY: `lp` is a live initialized `Loop`; `MUTEX` guards queue purges.
    unsafe {
        os::mutex_lock(mutex);
        for offset in [runtime::LOOP_THREAD_EVENTS, runtime::LOOP_FAST_EVENTS] {
            q::reovim_multiqueue_purge_events(lp.queue(offset));
        }
        os::mutex_unlock(mutex);
    }
}

fn size_live(lp: LiveEventLoop<'_>) -> usize {
    let mutex = lp.mutex_ptr();
    // SAFETY: `lp` is a live initialized `Loop`; `MUTEX` guards `LOOP_THREAD_EVENTS`.
    unsafe {
        os::mutex_lock(mutex);
        let result = q::reovim_multiqueue_size(lp.queue(runtime::LOOP_THREAD_EVENTS));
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
    fn nowait_poll_coalesce_respects_interval_and_wakeup() {
        assert!(!should_skip_nowait_poll_at(1_000_000, 0, false));
        assert!(should_skip_nowait_poll_at(1_100_000, 1_000_000, false));
        assert!(should_skip_nowait_poll_at(1_249_999, 1_000_000, false));
        assert!(!should_skip_nowait_poll_at(1_250_000, 1_000_000, false));
        assert!(!should_skip_nowait_poll_at(1_010_000, 1_000_000, true));
    }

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
        assert_eq!(
            offset_of!(EventLoop, children_items),
            runtime::CHILDREN_ITEMS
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
