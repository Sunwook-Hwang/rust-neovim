//! Loop scheduling and shutdown own their queue transitions in Rust.
use super::{multiqueue as q, runtime};
pub use crate::options::load as read;
use crate::runtime_rs::uv::{legacy, os};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    os_time::reovim_os_hrtime,
};
use core::{
    ffi::c_void,
    marker::PhantomData,
    mem,
    ptr::{self, NonNull},
};
pub unsafe fn write<T>(base: *mut c_void, offset: usize, value: T) {
    // SAFETY: Caller guarantees `base` is valid and `offset` holds a writable `T`.
    unsafe { ptr::write(base.byte_add(offset).cast::<T>(), value) }
}

/// Borrowed typed handle over a live native `Loop` (`event/loop.h`).
#[derive(Clone, Copy)]
pub(crate) struct LiveEventLoop<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveEventLoop<'a> {
    /// Wraps a non-null raw `Loop*` at an FFI boundary.
    ///
    /// # Safety
    /// If non-null, `ptr` must point to a live `Loop` for lifetime `'a`.
    #[inline(always)]
    pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    pub(crate) fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    pub(crate) fn field_ptr(self, offset: usize) -> *mut c_void {
        self.ptr.as_ptr().cast::<u8>().wrapping_add(offset).cast()
    }

    #[inline(always)]
    pub(crate) fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveEventLoop<'a>` guarantees `self.ptr` is a live `Loop` with valid field `offset`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    pub(crate) fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveEventLoop<'a>` guarantees `self.ptr` is a live `Loop` with writable field `offset`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }

    #[inline(always)]
    pub(crate) fn recursive(self) -> i32 {
        self.read_field(runtime::RECURSIVE)
    }

    #[inline(always)]
    pub(crate) fn set_recursive(self, value: i32) {
        self.write_field(runtime::RECURSIVE, value);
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
        let mutex = lp.field_ptr(runtime::MUTEX);
        os::mutex_lock(mutex);
        q::reovim_multiqueue_move_events(
            lp.queue(runtime::LOOP_FAST_EVENTS),
            lp.queue(runtime::LOOP_THREAD_EVENTS),
        );
        os::mutex_unlock(mutex);
    }
}
pub(crate) unsafe fn handle_loop_poll_timeout(handle: *mut c_void) {
    // SAFETY: Invoked by libuv poll timer callback; `handle->data` points to the `bool` timeout flag.
    unsafe {
        *legacy::handle_data(handle).cast::<bool>() = true;
    }
}
pub(crate) unsafe fn handle_loop_poll_timer_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv when the poll timer handle finishes closing; frees its owned `bool`.
    unsafe {
        reovim_xfree(legacy::handle_data(handle));
    }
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
    // SAFETY: Dispatched from `MultiQueue` with `argv[0] = Loop*` and `argv[1] = heap Event*`.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(*argv) else {
            return;
        };
        let eventp = (*argv.add(1)).cast::<q::Event>();
        q::reovim_multiqueue_put_event(lp.queue(runtime::LOOP_EVENTS), eventp.read());
        reovim_xfree(eventp.cast());
    }
}
unsafe fn init(loop_: *mut c_void, _data: *mut c_void) {
    // SAFETY: Caller passes writable uninitialized `Loop` storage on the main thread.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(loop_) else {
            return;
        };
        let uv = legacy::raw_loop(lp.as_ptr());
        legacy::init_loop(uv);
        lp.set_recursive(0);
        lp.write_field(runtime::CLOSING, false);
        legacy::set_loop_owner(uv, lp.as_ptr());
        lp.write_field(runtime::CHILDREN_SIZE, 0usize);
        lp.write_field(runtime::CHILDREN_CAPACITY, 0usize);
        lp.write_field(runtime::CHILDREN_ITEMS, ptr::null_mut::<c_void>());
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
        os::mutex_init(lp.field_ptr(runtime::MUTEX));
        legacy::init_wakeup(uv, lp.field_ptr(runtime::ASYNC_HANDLE), legacy::loop_wakeup);
        legacy::init_signal(uv, lp.field_ptr(runtime::CHILDREN_WATCHER));
        for offset in [
            runtime::CHILDREN_KILL_TIMER,
            runtime::POLL_TIMER,
            runtime::EXIT_DELAY_TIMER,
        ] {
            legacy::init_timer(uv, lp.field_ptr(offset));
        }
        let timeout = reovim_xmalloc(mem::size_of::<bool>());
        legacy::set_handle_data(lp.field_ptr(runtime::POLL_TIMER), timeout);
        crate::runtime_rs::uv::attach_if_main(lp.as_ptr());
    }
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

unsafe fn poll_uv(lp: LiveEventLoop<'_>, ms: i64) -> bool {
    let recursive = lp.recursive();
    lp.set_recursive(recursive.wrapping_add(1));
    if recursive != 0 {
        std::process::abort();
    }
    WAKE_PENDING.store(false, Ordering::Relaxed);
    let timer = lp.field_ptr(runtime::POLL_TIMER);
    let mode = poll_run_mode(ms);
    // SAFETY: `lp` is a live initialized `Loop` polled non-recursively on its owner thread.
    let expired = unsafe {
        let expired = legacy::handle_data(timer).cast::<bool>();
        *expired = false;
        if ms > 0 {
            legacy::start_timer(timer, legacy::loop_poll_timeout, ms as u64, ms as u64);
        }
        legacy::run_loop(legacy::raw_loop(lp.as_ptr()), mode);
        LAST_POLL_NS.store(reovim_os_hrtime(), Ordering::Relaxed);
        if ms > 0 {
            legacy::stop_timer(timer);
        }
        *expired
    };
    lp.set_recursive(lp.recursive().wrapping_sub(1));
    expired
}
unsafe fn poll(loop_: *mut c_void, ms: i64) -> bool {
    // SAFETY: Caller passes a live initialized `Loop` on the event loop thread.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(loop_) else {
            return false;
        };
        let expired = poll_uv(lp, ms);
        q::reovim_multiqueue_process_events(lp.queue(runtime::LOOP_FAST_EVENTS));
        expired
    }
}
unsafe fn schedule_fast(loop_: *mut c_void, event: q::Event) {
    // SAFETY: Caller passes a live initialized `Loop`; mutex guards `thread_events`.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(loop_) else {
            return;
        };
        let mutex = lp.field_ptr(runtime::MUTEX);
        os::mutex_lock(mutex);
        q::reovim_multiqueue_put_event(lp.queue(runtime::LOOP_THREAD_EVENTS), event);
        legacy::wake_loop(lp.field_ptr(runtime::ASYNC_HANDLE));
        WAKE_PENDING.store(true, Ordering::Release);
        os::mutex_unlock(mutex);
    }
}
unsafe fn schedule_deferred(loop_: *mut c_void, event: q::Event) {
    // SAFETY: Caller passes a live initialized `Loop`; `eventp` ownership transfers to `deferred_native`.
    unsafe {
        let eventp = reovim_xmalloc(mem::size_of::<q::Event>()).cast::<q::Event>();
        eventp.write(event);
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = loop_;
        argv[1] = eventp.cast();
        schedule_fast(
            loop_,
            q::Event {
                handler: Some(deferred_native),
                argv,
            },
        );
    }
}
unsafe fn on_put(_queue: *mut q::Queue, data: *mut c_void) {
    // SAFETY: `data` is the live `Loop` registered as the multiqueue's `on_put` owner.
    unsafe {
        if let Some(lp) = LiveEventLoop::from_raw(data)
            && lp.recursive() != 0
        {
            legacy::stop_loop(legacy::raw_loop(lp.as_ptr()));
        }
    }
}
unsafe fn close(loop_: *mut c_void, wait: bool) -> bool {
    // SAFETY: Caller owns teardown of a live initialized `Loop` on its owner thread.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(loop_) else {
            return true;
        };
        let mut result = true;
        crate::runtime_rs::uv::close_if_main(lp.as_ptr());
        lp.write_field(runtime::CLOSING, true);
        os::mutex_destroy(lp.field_ptr(runtime::MUTEX));
        for offset in [runtime::CHILDREN_WATCHER, runtime::CHILDREN_KILL_TIMER] {
            legacy::close_handle(lp.field_ptr(offset), None);
        }
        legacy::close_handle(
            lp.field_ptr(runtime::POLL_TIMER),
            Some(legacy::loop_poll_timer_closed),
        );
        for offset in [runtime::EXIT_DELAY_TIMER, runtime::ASYNC_HANDLE] {
            legacy::close_handle(lp.field_ptr(offset), None);
        }
        let start = if wait { reovim_os_hrtime() } else { 0 };
        let mut didstop = false;
        let uv = legacy::raw_loop(lp.as_ptr());
        loop {
            legacy::run_loop(uv, close_run_mode(didstop));
            if legacy::close_loop(uv) != runtime::BUSY || !wait {
                break;
            }
            if close_timed_out(reovim_os_hrtime(), start) {
                result = false;
                super::libuv_proc::retired::reovim_event_loop_report_hang(uv);
                break;
            }
            if !runtime::EXITFREE && !didstop {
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
        result
    }
}
unsafe fn purge(loop_: *mut c_void) {
    // SAFETY: Caller passes a live initialized `Loop`; mutex guards queue purges.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(loop_) else {
            return;
        };
        let mutex = lp.field_ptr(runtime::MUTEX);
        os::mutex_lock(mutex);
        for offset in [runtime::LOOP_THREAD_EVENTS, runtime::LOOP_FAST_EVENTS] {
            q::reovim_multiqueue_purge_events(lp.queue(offset));
        }
        os::mutex_unlock(mutex);
    }
}
unsafe fn size(loop_: *mut c_void) -> usize {
    // SAFETY: Caller passes a live initialized `Loop`; mutex guards `thread_events`.
    unsafe {
        let Some(lp) = LiveEventLoop::from_raw(loop_) else {
            return 0;
        };
        let mutex = lp.field_ptr(runtime::MUTEX);
        os::mutex_lock(mutex);
        let result = q::reovim_multiqueue_size(lp.queue(runtime::LOOP_THREAD_EVENTS));
        os::mutex_unlock(mutex);
        result
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C event loop entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this event loop entry point.
            unsafe { $kernel($($arg),*) }
        }
        pub use $entry as $helper;
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C event loop entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this event loop entry point.
            unsafe { $kernel($($arg),*) }
        }
    };
}
export!(entry "loop_init", entry_loop_init, reovim_event_loop_loop_init, init, (loop_: *mut c_void, data: *mut c_void) -> ());
export!(entry "loop_poll_events", entry_loop_poll_events, reovim_event_loop_loop_poll_events, poll, (loop_: *mut c_void, ms: i64) -> bool);
export!(entry "loop_schedule_fast", entry_loop_schedule_fast, reovim_event_loop_loop_schedule_fast, schedule_fast, (loop_: *mut c_void, event: q::Event) -> ());
export!(entry "loop_schedule_deferred", entry_loop_schedule_deferred, schedule_deferred, (loop_: *mut c_void, event: q::Event) -> ());
export!(entry "loop_on_put", entry_loop_on_put, on_put, (queue: *mut q::Queue, data: *mut c_void) -> ());
export!(entry "loop_close", entry_loop_close, reovim_event_loop_loop_close, close, (loop_: *mut c_void, wait: bool) -> bool);
export!(entry "loop_purge", entry_loop_purge, reovim_event_loop_loop_purge, purge, (loop_: *mut c_void) -> ());
export!(entry "loop_size", entry_loop_size, reovim_event_loop_loop_size, size, (loop_: *mut c_void) -> usize);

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
}
