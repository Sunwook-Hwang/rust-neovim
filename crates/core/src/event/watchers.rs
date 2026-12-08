//! Timer and signal callbacks preserve queue versus immediate dispatch.
use super::{
    loop_state::{LiveEventLoop, read, write},
    multiqueue as q, runtime,
};
use crate::runtime_rs::uv::legacy;
use core::{
    ffi::c_void,
    marker::PhantomData,
    ptr::{self, NonNull},
};
pub type TimeCallback = unsafe extern "C" fn(*mut c_void, *mut c_void);
type SignalCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void);
fn should_skip_blockable_tick(blockable: bool, queue_is_empty: impl FnOnce() -> bool) -> bool {
    blockable && !queue_is_empty()
}

/// Borrowed typed handle over a live native `TimeWatcher`.
#[derive(Clone, Copy)]
struct LiveTimeWatcher<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveTimeWatcher<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live `TimeWatcher` for `'a`.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(runtime::TIME_UV)
            .cast()
    }

    #[inline(always)]
    fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveTimeWatcher<'a>` guarantees `self.ptr` is a live `TimeWatcher`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveTimeWatcher<'a>` guarantees `self.ptr` is a live writable `TimeWatcher`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }
}

/// Borrowed typed handle over a live native `SignalWatcher`.
#[derive(Clone, Copy)]
struct LiveSignalWatcher<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveSignalWatcher<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live `SignalWatcher` for `'a`.
    #[inline(always)]
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[inline(always)]
    fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    fn uv_ptr(self) -> *mut c_void {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(runtime::SIGNAL_UV)
            .cast()
    }

    #[inline(always)]
    fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveSignalWatcher<'a>` guarantees `self.ptr` is a live `SignalWatcher`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveSignalWatcher<'a>` guarantees `self.ptr` is a live writable `SignalWatcher`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }
}

unsafe fn dispatch(
    queue: *mut q::Queue,
    handler: unsafe extern "C" fn(*mut *mut c_void),
    watcher: *mut c_void,
) {
    // SAFETY: Caller passes null or a valid `MultiQueue` and live `watcher` pointer.
    unsafe {
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = watcher;
        if queue.is_null() {
            handler(argv.as_mut_ptr());
        } else {
            q::reovim_multiqueue_put_event(
                queue,
                q::Event {
                    handler: Some(handler),
                    argv,
                },
            );
        }
    }
}
unsafe fn time_init(loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void) {
    // SAFETY: Caller passes valid `Loop` and writable `TimeWatcher` storage.
    unsafe {
        let (Some(lp), Some(w)) = (
            LiveEventLoop::from_raw(loop_),
            LiveTimeWatcher::from_raw(watcher),
        ) else {
            return;
        };
        let uv = w.uv_ptr();
        legacy::init_timer(legacy::raw_loop(lp.as_ptr()), uv);
        legacy::set_handle_data(uv, w.as_ptr());
        w.write_field(runtime::TIME_DATA, data);
        w.write_field(runtime::TIME_EVENTS, lp.queue(runtime::LOOP_FAST_EVENTS));
        w.write_field(runtime::TIME_BLOCKABLE, false);
    }
}
unsafe fn time_start(watcher: *mut c_void, callback: TimeCallback, timeout: u64, repeat: u64) {
    // SAFETY: Caller passes an initialized `TimeWatcher` on the event loop thread.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(watcher) else {
            return;
        };
        w.write_field(runtime::TIME_CB, Some(callback));
        legacy::start_timer(w.uv_ptr(), legacy::time_watcher_tick, timeout, repeat);
    }
}
unsafe fn time_stop(watcher: *mut c_void) {
    // SAFETY: Caller passes an initialized `TimeWatcher` on the event loop thread.
    unsafe {
        if let Some(w) = LiveTimeWatcher::from_raw(watcher) {
            legacy::stop_timer(w.uv_ptr());
        }
    }
}
unsafe fn time_close(watcher: *mut c_void, callback: Option<TimeCallback>) {
    // SAFETY: Caller passes an initialized `TimeWatcher` on the event loop thread.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(watcher) else {
            return;
        };
        w.write_field(runtime::TIME_CLOSE_CB, callback);
        legacy::close_handle(w.uv_ptr(), Some(legacy::time_watcher_closed));
    }
}
unsafe extern "C" fn time_event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(*argv) else {
            return;
        };
        let callback = w.read_field::<TimeCallback>(runtime::TIME_CB);
        callback(w.as_ptr(), w.read_field(runtime::TIME_DATA));
    }
}
pub(crate) unsafe fn handle_time_watcher_tick(handle: *mut c_void) {
    // SAFETY: Invoked by libuv timer tick with `handle->data` pointing to the `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let events = w.read_field::<*mut q::Queue>(runtime::TIME_EVENTS);
        if should_skip_blockable_tick(w.read_field::<bool>(runtime::TIME_BLOCKABLE), || {
            events.is_null() || q::reovim_multiqueue_empty(events)
        }) {
            return;
        }
        dispatch(events, time_event_native, w.as_ptr());
    }
}
unsafe extern "C" fn time_close_event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the closing `TimeWatcher`.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(*argv) else {
            return;
        };
        let callback = w.read_field::<TimeCallback>(runtime::TIME_CLOSE_CB);
        callback(w.as_ptr(), w.read_field(runtime::TIME_DATA));
    }
}
pub(crate) unsafe fn handle_time_watcher_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the timer handle finishes closing.
    unsafe {
        let Some(w) = LiveTimeWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if w.read_field::<Option<TimeCallback>>(runtime::TIME_CLOSE_CB)
            .is_some()
        {
            dispatch(
                w.read_field(runtime::TIME_EVENTS),
                time_close_event_native,
                w.as_ptr(),
            );
        }
    }
}
unsafe fn signal_init(loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void) {
    // SAFETY: Caller passes valid `Loop` and writable `SignalWatcher` storage.
    unsafe {
        let (Some(lp), Some(w)) = (
            LiveEventLoop::from_raw(loop_),
            LiveSignalWatcher::from_raw(watcher),
        ) else {
            return;
        };
        let uv = w.uv_ptr();
        legacy::init_signal(legacy::raw_loop(lp.as_ptr()), uv);
        legacy::set_handle_data(uv, w.as_ptr());
        w.write_field(runtime::SIGNAL_DATA, data);
        w.write_field(runtime::SIGNAL_CB, None::<SignalCallback>);
        w.write_field(runtime::SIGNAL_EVENTS, lp.queue(runtime::LOOP_FAST_EVENTS));
    }
}
unsafe fn signal_start(watcher: *mut c_void, callback: SignalCallback, number: i32) {
    // SAFETY: Caller passes an initialized `SignalWatcher` on the event loop thread.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(watcher) else {
            return;
        };
        w.write_field(runtime::SIGNAL_CB, Some(callback));
        legacy::start_signal(w.uv_ptr(), legacy::signal_watcher_notification, number);
    }
}
unsafe fn signal_stop(watcher: *mut c_void) {
    // SAFETY: Caller passes an initialized `SignalWatcher` on the event loop thread.
    unsafe {
        if let Some(w) = LiveSignalWatcher::from_raw(watcher) {
            legacy::stop_signal(w.uv_ptr());
        }
    }
}
unsafe fn signal_close(watcher: *mut c_void, callback: Option<TimeCallback>) {
    // SAFETY: Caller passes an initialized `SignalWatcher` on the event loop thread.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(watcher) else {
            return;
        };
        w.write_field(runtime::SIGNAL_CLOSE_CB, callback);
        legacy::close_handle(w.uv_ptr(), Some(legacy::signal_watcher_closed));
    }
}
unsafe extern "C" fn signal_event_native(argv: *mut *mut c_void) {
    // SAFETY: Dispatched from `MultiQueue` with `argv[0]` holding the live `SignalWatcher`.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(*argv) else {
            return;
        };
        let callback = w.read_field::<SignalCallback>(runtime::SIGNAL_CB);
        callback(
            w.as_ptr(),
            legacy::signal_number(w.uv_ptr()),
            w.read_field(runtime::SIGNAL_DATA),
        );
    }
}
pub(crate) unsafe fn handle_signal_watcher_notification(handle: *mut c_void, _number: i32) {
    // SAFETY: Invoked by libuv on signal delivery with `handle->data` pointing to `SignalWatcher`.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        dispatch(
            w.read_field(runtime::SIGNAL_EVENTS),
            signal_event_native,
            w.as_ptr(),
        );
    }
}
pub(crate) unsafe fn handle_signal_watcher_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the signal handle finishes closing.
    unsafe {
        let Some(w) = LiveSignalWatcher::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if let Some(callback) = w.read_field::<Option<TimeCallback>>(runtime::SIGNAL_CLOSE_CB) {
            callback(w.as_ptr(), w.read_field(runtime::SIGNAL_DATA));
        }
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C watcher entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this watcher entry point.
            unsafe { $kernel($($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C watcher entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the `# Safety` contract for this watcher entry point.
            unsafe { $kernel($($arg),*) }
        }
        pub use $entry as $helper;
    };
}
export!(entry "time_watcher_init", entry_time_watcher_init, time_init, (loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void) -> ());
export!(entry "time_watcher_start", entry_time_watcher_start, time_start, (watcher: *mut c_void, callback: TimeCallback, timeout: u64, repeat: u64) -> ());
export!(entry "time_watcher_stop", entry_time_watcher_stop, time_stop, (watcher: *mut c_void) -> ());
export!(entry "time_watcher_close", entry_time_watcher_close, time_close, (watcher: *mut c_void, callback: Option<TimeCallback>) -> ());
export!(entry "signal_watcher_init", entry_signal_watcher_init, reovim_event_signal_signal_watcher_init, signal_init, (loop_: *mut c_void, watcher: *mut c_void, data: *mut c_void) -> ());
export!(entry "signal_watcher_start", entry_signal_watcher_start, reovim_event_signal_signal_watcher_start, signal_start, (watcher: *mut c_void, callback: SignalCallback, number: i32) -> ());
export!(entry "signal_watcher_stop", entry_signal_watcher_stop, reovim_event_signal_signal_watcher_stop, signal_stop, (watcher: *mut c_void) -> ());
export!(entry "signal_watcher_close", entry_signal_watcher_close, reovim_event_signal_signal_watcher_close, signal_close, (watcher: *mut c_void, callback: Option<TimeCallback>) -> ());

pub use entry_time_watcher_close as time_watcher_close;
pub use entry_time_watcher_init as time_watcher_init;
pub use entry_time_watcher_start as time_watcher_start;
pub use entry_time_watcher_stop as time_watcher_stop;

#[cfg(test)]
mod tests {
    use super::should_skip_blockable_tick;

    #[test]
    fn blockable_timer_ticks_skip_only_when_queue_is_nonempty() {
        assert!(!should_skip_blockable_tick(false, || {
            panic!("non-blockable timer must not inspect queue")
        }));
        assert!(!should_skip_blockable_tick(true, || true));
        assert!(should_skip_blockable_tick(true, || false));
    }
}
