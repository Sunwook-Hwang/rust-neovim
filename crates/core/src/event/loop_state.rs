//! Loop scheduling and shutdown own their queue transitions in Rust.
use super::{
    multiqueue as q,
    runtime::{self, Host, native_host, runtime_hf},
};
use crate::runtime_rs::uv::{legacy, os};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    os_time::reovim_os_hrtime,
};
use core::{ffi::c_void, mem, ptr};
pub(crate) unsafe fn read<T: Copy>(base: *mut c_void, offset: usize) -> T {
    unsafe { ptr::read(base.byte_add(offset).cast::<T>()) }
}
pub(crate) unsafe fn write<T>(base: *mut c_void, offset: usize, value: T) {
    unsafe { ptr::write(base.byte_add(offset).cast::<T>(), value) }
}
unsafe fn queue(loop_: *mut c_void, offset: usize) -> *mut q::Queue {
    unsafe { read(loop_, offset) }
}
unsafe extern "C" fn on_put_cb(_queue: *mut q::Queue, data: *mut c_void) {
    unsafe { on_put(ptr::null_mut(), data, native_host()) }
}
pub(crate) unsafe fn handle_loop_wakeup(handle: *mut c_void) {
    unsafe { async_callback(handle, native_host()) }
}
pub(crate) unsafe fn handle_loop_poll_timeout(handle: *mut c_void) {
    unsafe { timer_callback(handle, native_host()) }
}
pub(crate) unsafe fn handle_loop_poll_timer_closed(handle: *mut c_void) {
    unsafe { timer_close(handle, native_host()) }
}
pub(crate) unsafe fn handle_loop_close_walk(handle: *mut c_void, data: *mut c_void) {
    unsafe { walk(handle, data, native_host()) }
}
unsafe extern "C" fn deferred_native(argv: *mut *mut c_void) {
    unsafe { deferred(argv, native_host()) }
}
unsafe fn init(loop_: *mut c_void, _data: *mut c_void, _h: &Host) {
    unsafe {
        let uv = legacy::raw_loop(loop_);
        legacy::init_loop(uv);
        write(loop_, runtime::RECURSIVE, 0i32);
        write(loop_, runtime::CLOSING, false);
        legacy::set_loop_owner(uv, loop_);
        write(loop_, runtime::CHILDREN_SIZE, 0usize);
        write(loop_, runtime::CHILDREN_CAPACITY, 0usize);
        write(loop_, runtime::CHILDREN_ITEMS, ptr::null_mut::<c_void>());
        let events = q::reovim_multiqueue_new(Some(on_put_cb), loop_, runtime_hf::allocation());
        write(loop_, runtime::LOOP_EVENTS, events);
        write(
            loop_,
            runtime::LOOP_FAST_EVENTS,
            q::reovim_multiqueue_new_child(events, runtime_hf::allocation()),
        );
        write(
            loop_,
            runtime::LOOP_THREAD_EVENTS,
            q::reovim_multiqueue_new(None, ptr::null_mut(), runtime_hf::allocation()),
        );
        os::mutex_init(loop_.byte_add(runtime::MUTEX));
        legacy::init_wakeup(
            uv,
            loop_.byte_add(runtime::ASYNC_HANDLE),
            legacy::loop_wakeup,
        );
        legacy::init_signal(uv, loop_.byte_add(runtime::CHILDREN_WATCHER));
        for offset in [
            runtime::CHILDREN_KILL_TIMER,
            runtime::POLL_TIMER,
            runtime::EXIT_DELAY_TIMER,
        ] {
            legacy::init_timer(uv, loop_.byte_add(offset));
        }
        let timeout = reovim_xmalloc(mem::size_of::<bool>(), runtime_hf::allocation());
        legacy::set_handle_data(loop_.byte_add(runtime::POLL_TIMER), timeout);
        crate::runtime_rs::uv::attach_if_main(loop_);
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
pub(crate) fn can_skip_nowait_poll(now_ns: u64) -> bool {
    should_skip_nowait_poll_at(
        now_ns,
        LAST_POLL_NS.load(Ordering::Relaxed),
        WAKE_PENDING.load(Ordering::Acquire),
    )
}

unsafe fn poll_uv(loop_: *mut c_void, ms: i64, _h: &Host) -> bool {
    unsafe {
        let recursive = read::<i32>(loop_, runtime::RECURSIVE);
        write(loop_, runtime::RECURSIVE, recursive.wrapping_add(1));
        if recursive != 0 {
            std::process::abort();
        }
        WAKE_PENDING.store(false, Ordering::Relaxed);
        let timer = loop_.byte_add(runtime::POLL_TIMER);
        let expired = legacy::handle_data(timer).cast::<bool>();
        *expired = false;
        let mut mode = runtime::RUN_ONCE;
        if ms > 0 {
            legacy::start_timer(timer, legacy::loop_poll_timeout, ms as u64, ms as u64);
        } else if ms == 0 {
            mode = runtime::RUN_NOWAIT;
        }
        legacy::run_loop(legacy::raw_loop(loop_), mode);
        LAST_POLL_NS.store(reovim_os_hrtime(), Ordering::Relaxed);
        if ms > 0 {
            legacy::stop_timer(timer);
        }
        write(
            loop_,
            runtime::RECURSIVE,
            read::<i32>(loop_, runtime::RECURSIVE).wrapping_sub(1),
        );
        *expired
    }
}
unsafe fn poll(loop_: *mut c_void, ms: i64, h: &Host) -> bool {
    unsafe {
        let expired = poll_uv(loop_, ms, h);
        q::reovim_multiqueue_process_events(
            queue(loop_, runtime::LOOP_FAST_EVENTS),
            runtime_hf::allocation(),
        );
        expired
    }
}
unsafe fn schedule_fast(loop_: *mut c_void, event: q::Event, _h: &Host) {
    unsafe {
        let mutex = loop_.byte_add(runtime::MUTEX);
        os::mutex_lock(mutex);
        q::reovim_multiqueue_put_event(
            queue(loop_, runtime::LOOP_THREAD_EVENTS),
            event,
            runtime_hf::allocation(),
        );
        legacy::wake_loop(loop_.byte_add(runtime::ASYNC_HANDLE));
        WAKE_PENDING.store(true, Ordering::Release);
        os::mutex_unlock(mutex);
    }
}
unsafe fn schedule_deferred(loop_: *mut c_void, event: q::Event, h: &Host) {
    unsafe {
        let eventp =
            reovim_xmalloc(mem::size_of::<q::Event>(), runtime_hf::allocation()).cast::<q::Event>();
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
            h,
        );
    }
}
unsafe fn deferred(argv: *mut *mut c_void, _h: &Host) {
    unsafe {
        let loop_ = *argv;
        let eventp = (*argv.add(1)).cast::<q::Event>();
        q::reovim_multiqueue_put_event(
            queue(loop_, runtime::LOOP_EVENTS),
            eventp.read(),
            runtime_hf::allocation(),
        );
        reovim_xfree(eventp.cast(), runtime_hf::allocation());
    }
}
unsafe fn on_put(_queue: *mut q::Queue, data: *mut c_void, _h: &Host) {
    unsafe {
        if read::<i32>(data, runtime::RECURSIVE) != 0 {
            legacy::stop_loop(legacy::raw_loop(data));
        }
    }
}
unsafe fn walk(handle: *mut c_void, _data: *mut c_void, _h: &Host) {
    unsafe {
        if legacy::handle_is_closing(handle) == 0 {
            legacy::close_handle(handle, None);
        }
    }
}
unsafe fn close(loop_: *mut c_void, wait: bool, _h: &Host) -> bool {
    unsafe {
        let mut result = true;
        crate::runtime_rs::uv::close_if_main(loop_);
        write(loop_, runtime::CLOSING, true);
        os::mutex_destroy(loop_.byte_add(runtime::MUTEX));
        for offset in [runtime::CHILDREN_WATCHER, runtime::CHILDREN_KILL_TIMER] {
            legacy::close_handle(loop_.byte_add(offset), None);
        }
        legacy::close_handle(
            loop_.byte_add(runtime::POLL_TIMER),
            Some(legacy::loop_poll_timer_closed),
        );
        for offset in [runtime::EXIT_DELAY_TIMER, runtime::ASYNC_HANDLE] {
            legacy::close_handle(loop_.byte_add(offset), None);
        }
        let start = if wait { reovim_os_hrtime() } else { 0 };
        let mut didstop = false;
        let uv = legacy::raw_loop(loop_);
        loop {
            legacy::run_loop(
                uv,
                if didstop {
                    runtime::RUN_DEFAULT
                } else {
                    runtime::RUN_NOWAIT
                },
            );
            if legacy::close_loop(uv) != runtime::BUSY || !wait {
                break;
            }
            if reovim_os_hrtime().wrapping_sub(start) / 1_000_000_000 >= 2 {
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
            q::reovim_multiqueue_free(queue(loop_, offset), runtime_hf::allocation());
        }
        reovim_xfree(
            read(loop_, runtime::CHILDREN_ITEMS),
            runtime_hf::allocation(),
        );
        result
    }
}
unsafe fn purge(loop_: *mut c_void, _h: &Host) {
    unsafe {
        let mutex = loop_.byte_add(runtime::MUTEX);
        os::mutex_lock(mutex);
        for offset in [runtime::LOOP_THREAD_EVENTS, runtime::LOOP_FAST_EVENTS] {
            q::reovim_multiqueue_purge_events(queue(loop_, offset), runtime_hf::allocation());
        }
        os::mutex_unlock(mutex);
    }
}
unsafe fn size(loop_: *mut c_void, _h: &Host) -> usize {
    unsafe {
        let mutex = loop_.byte_add(runtime::MUTEX);
        os::mutex_lock(mutex);
        let result = q::reovim_multiqueue_size(
            queue(loop_, runtime::LOOP_THREAD_EVENTS),
            runtime_hf::allocation(),
        );
        os::mutex_unlock(mutex);
        result
    }
}
unsafe fn async_callback(handle: *mut c_void, _h: &Host) {
    unsafe {
        let loop_ = legacy::handle_loop_owner(handle);
        let mutex = loop_.byte_add(runtime::MUTEX);
        os::mutex_lock(mutex);
        q::reovim_multiqueue_move_events(
            queue(loop_, runtime::LOOP_FAST_EVENTS),
            queue(loop_, runtime::LOOP_THREAD_EVENTS),
            runtime_hf::allocation(),
        );
        os::mutex_unlock(mutex);
    }
}
unsafe fn timer_callback(handle: *mut c_void, _h: &Host) {
    unsafe {
        *legacy::handle_data(handle).cast::<bool>() = true;
    }
}
unsafe fn timer_close(handle: *mut c_void, _h: &Host) {
    unsafe {
        reovim_xfree(legacy::handle_data(handle), runtime_hf::allocation());
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        pub(crate) unsafe fn $helper($($arg: $ty,)* host: *const Host) -> $ret {
            unsafe { $kernel($($arg,)* &*host) }
        }
        /// # Safety
        /// Retains Neovim's C event loop entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C event loop entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* native_host()) }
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
}
